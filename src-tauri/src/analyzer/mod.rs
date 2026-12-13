pub mod formatter;
pub mod index;

use crate::hmr::simulator::check_lua_syntax;
use crate::redlookup::{normalize_hex, RedLookupEngine};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: String, // "error" | "warning" | "info"
    pub category: String, // "manifest" | "hash" | "resmon" | "security" | "lifecycle" | "idiom"
    pub message: String,
    pub suggestion: Option<String>,
    pub file_path: String,
    pub line: usize, // 1-based
    pub col: usize,  // 1-based
    pub end_col: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventNode {
    pub name: String,
    pub kind: String, // "register" | "trigger_server" | "trigger_client" | "trigger_local" | "rpc_register" | "rpc_call" | "export"
    pub resource: String,
    pub file_path: String,
    pub line: usize,
    pub context: String, // "server" | "client" | "shared"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceInfo {
    pub name: String,
    pub path: String,
    pub category: Option<String>,
    pub game: Option<String>,
    pub has_rdr3_warning: bool,
    pub lua54: bool,
    pub has_nui: bool,
    pub has_stream: bool,
    pub dependencies: Vec<String>,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameworkBadge {
    pub id: String,
    pub label: String,
    pub version_hint: Option<String>,
    pub resources: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceAnalysis {
    pub root_path: String,
    pub workspace_kind: String, // "server" | "resource" | "folder"
    pub parent_server_root: Option<String>,
    pub frameworks: Vec<FrameworkBadge>,
    pub resources: Vec<ResourceInfo>,
    pub events: Vec<EventNode>,
    pub diagnostics: Vec<Diagnostic>,
    pub total_files: usize,
    pub symbols: Vec<index::Symbol>,
}

fn has_txdata_server_cfg(root: &Path) -> bool {
    let txdata = root.join("txData");
    if !txdata.is_dir() {
        return false;
    }
    if let Ok(entries) = fs::read_dir(&txdata) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("server.cfg").is_file() {
                return true;
            }
        }
    }
    false
}

/// Classify whether an opened folder is a full RedM server, a single RedM resource/script, or a plain folder.
/// When a single resource sits inside a server's `resources/` tree, also returns the enclosing server root.
pub fn classify_workspace_root(root: &Path) -> (&'static str, Option<String>) {
    if root.join("fxmanifest.lua").is_file() || root.join("__resource.lua").is_file() {
        let mut cur = root.parent();
        for _ in 0..4 {
            let Some(ancestor) = cur else { break };
            if ancestor.join("server.cfg").is_file() {
                return ("resource", Some(ancestor.to_string_lossy().to_string()));
            }
            cur = ancestor.parent();
        }
        return ("resource", None);
    }

    if root.join("server.cfg").is_file()
        || root.join("resources").is_dir()
        || root.join("server-data").join("server.cfg").is_file()
        || has_txdata_server_cfg(root)
    {
        return ("server", None);
    }

    ("folder", None)
}

static RE_INVOKE_NATIVE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"Citizen\.InvokeNative\s*\(\s*(0x[0-9A-Fa-f]{8,16})").unwrap());
static RE_HEX_TOKEN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b(0x[0-9A-Fa-f]{8,16})\b").unwrap());
static RE_QUOTED_STRING: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"['"]([a-zA-Z0-9_]{3,64})['"]"#).unwrap());
static RE_WAIT_ZERO: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b(?:Citizen\.)?Wait\s*\(\s*0\s*\)").unwrap());
static RE_SQL_CALL: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b(?:(?:MySQL|exports\.oxmysql|FeatherSQL)[.:](?:query|scalar|single|insert|update|execute|prepare)(?:\.await)?|(?:FeatherDB|DB)\.(?:query|one|value|insert|exec))\s*\(")
        .unwrap()
});

/// Only the first argument forms the statement. A concatenated bound value,
/// a string containing dot characters and Lua's varargs are distinct from `..`.
fn sql_concatenation(content: &str) -> BTreeMap<usize, (usize, usize)> {
    let mut lines = BTreeMap::new();
    if !content.contains("..") || !RE_SQL_CALL.is_match(content) {
        return lines;
    }
    let masked = formatter::lua_code_mask(content);
    let mut line = 1;
    let mut line_start = 0;
    let bytes = masked.as_bytes();
    let mut calls = RE_SQL_CALL.find_iter(&masked).peekable();
    let mut next = None;
    let mut active = None;
    let mut stack = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if calls.peek().is_some_and(|m| m.start() == i) {
            let call = calls.next().unwrap();
            let col = i - line_start + 1;
            let len = call.as_str().lines().next().unwrap_or("").len();
            next = Some((line, col, col + len));
        }
        match bytes[i] {
            b'\n' => {
                line += 1;
                line_start = i + 1;
            }
            b'(' | b'{' | b'[' => {
                stack.push((active, next.is_some()));
                active = next.take().or(active);
            }
            b')' | b'}' | b']' => active = stack.pop().and_then(|(parent, _)| parent),
            b',' if stack.last().is_some_and(|(_, driver)| *driver) => active = None,
            b'.' if bytes.get(i + 1) == Some(&b'.') => {
                if bytes.get(i + 2) == Some(&b'.') {
                    i += 2;
                } else if let Some((row, start, end)) = active {
                    lines.entry(row).or_insert((start, end));
                }
            }
            _ => {}
        }
        i += 1;
    }
    lines
}

static RE_NET_EVENT_DEF: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?:RegisterNetEvent|RegisterServerEvent|AddEventHandler)\s*\(\s*['"]([^'"]+)['"]"#)
        .unwrap()
});
static RE_TRIGGER_SERVER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"TriggerServerEvent\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static RE_TRIGGER_CLIENT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"TriggerClientEvent\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static RE_TRIGGER_LOCAL: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"TriggerEvent\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static RE_RPC_REGISTER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"RPC:Register\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static RE_RPC_CALL: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"RPC:Call(?:Async)?\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static RE_EXPORT_DEF: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"exports\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static RE_STATEBAG_NESTED: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\.state\.[a-zA-Z0-9_]+\.[a-zA-Z0-9_]+\s*=").unwrap());
static RE_GET_HASH_KEY: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"GetHashKey\s*\(\s*['"]([^'"]+)['"]\s*\)"#).unwrap());
static RE_LEGACY_VORP: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"TriggerEvent\s*\(\s*['"]getCore['"]"#).unwrap());
static RE_LEGACY_REDEM: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"TriggerEvent\s*\(\s*['"]redemrp:getPlayerFromId['"]"#).unwrap());
static RE_KIBOOK_PATH: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"@(redm-uiprompt|redm-uifeed)/"#).unwrap());
static RE_SENSITIVE_HANDLER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"function\s*\([^)]*\b(amount|price|money|gold|count|qty|reward|cash)\b"#).unwrap()
});

pub fn classify_file_context(rel_path: &str) -> String {
    let lower = rel_path.replace('\\', "/").to_ascii_lowercase();
    if lower.ends_with("fxmanifest.lua") || lower.ends_with("__resource.lua") {
        return "manifest".into();
    }
    if lower.ends_with(".sql") {
        return "sql".into();
    }
    if lower.contains("/stream/")
        || lower.ends_with(".ymap")
        || lower.ends_with(".ytyp")
        || lower.ends_with(".ydr")
        || lower.ends_with(".ytd")
        || lower.ends_with(".ymt")
    {
        return "stream".into();
    }
    if lower.contains("/html/")
        || lower.contains("/ui/")
        || lower.contains("/web/")
        || lower.contains("/nui/")
        || lower.ends_with(".vue")
        || lower.ends_with(".html")
        || lower.ends_with(".css")
        || lower.ends_with(".scss")
    {
        return "nui".into();
    }
    if lower.contains("/server/")
        || lower.contains("sv_")
        || lower.contains("_sv.")
        || lower.ends_with("server.lua")
    {
        return "server".into();
    }
    if lower.contains("/client/")
        || lower.contains("cl_")
        || lower.contains("_cl.")
        || lower.ends_with("client.lua")
    {
        return "client".into();
    }
    if lower.contains("config") || lower.ends_with(".cfg") {
        return "config".into();
    }
    if lower.contains("/shared/") || lower.contains("sh_") {
        return "shared".into();
    }
    "shared".into()
}

/// Extract unique hex literals and candidate RedM asset/blip/control tokens from source code
/// for ultra-fast batch resolution against RedLookup SQLite.
pub fn extract_resolvable_tokens(content: &str) -> Vec<String> {
    let mut set = BTreeSet::new();
    for cap in RE_HEX_TOKEN.captures_iter(content) {
        if let Some(m) = cap.get(1) {
            set.insert(m.as_str().to_string());
        }
    }
    for cap in RE_QUOTED_STRING.captures_iter(content) {
        if let Some(m) = cap.get(1) {
            let s = m.as_str();
            let lower = s.to_ascii_lowercase();
            // Filter to likely RedM asset / blip / ped / vehicle / control identifiers
            if lower.starts_with("blip_")
                || lower.starts_with("a_c_")
                || lower.starts_with("a_m_")
                || lower.starts_with("a_f_")
                || lower.starts_with("cs_")
                || lower.starts_with("u_m_")
                || lower.starts_with("u_f_")
                || lower.starts_with("mp_")
                || lower.starts_with("p_")
                || lower.starts_with("s_")
                || lower.starts_with("input_")
                || lower.contains("wagon")
                || lower.contains("coach")
                || lower.contains("horse")
                || lower.contains("boat")
            {
                set.insert(s.to_string());
            }
        }
    }
    set.into_iter().take(250).collect()
}

/// Run deterministic RedM static analysis (manifest, native hashes, resmon, security, lifecycle, idioms)
/// on a single file in milliseconds.
pub fn lint_lua_content(
    file_path: &str,
    content: &str,
    context: &str,
    redlookup: Option<&RedLookupEngine>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    // With no reference data loaded, nothing can be called "unknown": stay quiet instead of
    // flagging every native in the file as an error.
    let redlookup = redlookup.filter(|rl| rl.has_data());
    let lower_path = file_path.replace('\\', "/").to_ascii_lowercase();
    let is_manifest = lower_path.ends_with("fxmanifest.lua");

    // 0. Real Lua 5.4 syntax verification via vendored mlua parser (<1ms, zero execution)
    if let Some((err_line, err_msg)) = check_lua_syntax(file_path, content) {
        diags.push(Diagnostic {
            code: "LUA001".into(),
            severity: "error".into(),
            category: "syntax".into(),
            message: format!("Lua 5.4 syntax error: {}", err_msg),
            suggestion: Some("Fix the Lua syntax error on this line before reloading.".into()),
            file_path: file_path.into(),
            line: err_line,
            col: 1,
            end_col: content
                .lines()
                .nth(err_line.saturating_sub(1))
                .map(|l| l.len().max(1) + 1)
                .unwrap_or(10),
        });
    }

    // 1. Manifest rules
    if is_manifest {
        let is_rdr3 = content.contains("'rdr3'") || content.contains("\"rdr3\"");
        if is_rdr3 && !content.contains("rdr3_warning") {
            diags.push(Diagnostic {
                code: "REDM001".into(),
                severity: "error".into(),
                category: "manifest".into(),
                message: "Missing mandatory `rdr3_warning` declaration for RedM (`game 'rdr3'`).".into(),
                suggestion: Some("Add: rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'".into()),
                file_path: file_path.into(),
                line: 1,
                col: 1,
                end_col: 20,
            });
        }
        if !content.contains("lua54") {
            diags.push(Diagnostic {
                code: "REDM002".into(),
                severity: "warning".into(),
                category: "manifest".into(),
                message: "Manifest does not enable `lua54 'yes'`.".into(),
                suggestion: Some("Add `lua54 'yes'` for generational GC, compile-time backtick hashes, and Asset Escrow support.".into()),
                file_path: file_path.into(),
                line: 1,
                col: 1,
                end_col: 15,
            });
        }
    }

    // Whole-file lifecycle tracking
    let spawns_persistent = content.contains("UiPromptRegisterBegin")
        || content.contains("BlipAddForCoords")
        || content.contains("BlipAddForEntity")
        || content.contains("Citizen.InvokeNative(0x04F97DE45A519419") // UI_PROMPT_REGISTER_BEGIN
        || content.contains("Citizen.InvokeNative(0x554D9D53F696D002"); // BLIP_ADD_FOR_COORDS
    let has_resource_stop = content.contains("onResourceStop");
    if !is_manifest && context == "client" && spawns_persistent && !has_resource_stop {
        diags.push(Diagnostic {
            code: "LIFECYCLE001".into(),
            severity: "warning".into(),
            category: "lifecycle".into(),
            message: "Creates UI Prompts or Blips without an `onResourceStop` cleanup handler.".into(),
            suggestion: Some("Add `AddEventHandler('onResourceStop', function(res) ... end)` to delete prompts and blips when the resource stops or restarts.".into()),
            file_path: file_path.into(),
            line: 1,
            col: 1,
            end_col: 1,
        });
    }

    let lines: Vec<&str> = content.lines().collect();
    let sql_concat = sql_concatenation(content);
    let mut in_tight_loop = false;
    let mut loop_start_line = 0usize;

    for (idx, line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim();
        if trimmed.starts_with("--") {
            continue;
        }

        // Track while true loops
        if trimmed.contains("while true do") {
            in_tight_loop = true;
            loop_start_line = line_no;
        } else if in_tight_loop && (trimmed == "end" || trimmed == "end)") && line_no > loop_start_line + 1 {
            in_tight_loop = false;
        }

        // 2. Verify Citizen.InvokeNative(0x...) hashes against RedLookup DB
        if let Some(rl) = redlookup {
            for cap in RE_INVOKE_NATIVE.captures_iter(line) {
                if let Some(m) = cap.get(1) {
                    let raw_hex = m.as_str();
                    let norm = normalize_hex(raw_hex);
                    if let Ok(None) = rl.lookup_exact(&norm) {
                        diags.push(Diagnostic {
                            code: "REDM003".into(),
                            severity: "error".into(),
                            category: "hash".into(),
                            message: format!("Unverified native hash `{}` not found in RedLookup RDR3/CFX database.", norm),
                            suggestion: Some("Press Ctrl+K to search verified RDR3/CFX natives in RedLookup (guards against typoed or FiveM-only hashes).".into()),
                            file_path: file_path.into(),
                            line: line_no,
                            col: m.start() + 1,
                            end_col: m.end() + 1,
                        });
                    }
                }
            }
        }

        // 3. Resmon performance: Wait(0) inside while true with distance checks
        if in_tight_loop && RE_WAIT_ZERO.is_match(line) {
            let window_end = (idx + 12).min(lines.len());
            let snippet = lines[loop_start_line.saturating_sub(1)..window_end].join("\n");
            let has_adaptive = snippet.contains("Wait(500)")
                || snippet.contains("Wait(1000)")
                || snippet.contains("Wait(sleep")
                || snippet.contains("Wait(wait")
                || snippet.contains("Wait(ms");
            if !has_adaptive && (snippet.contains("GetEntityCoords") || snippet.contains("Vdist") || snippet.contains("#(")) {
                diags.push(Diagnostic {
                    code: "RESMON001".into(),
                    severity: "warning".into(),
                    category: "resmon".into(),
                    message: "Unconditional `Wait(0)` loop running distance/coord checks every frame (high client `resmon` cost).".into(),
                    suggestion: Some("Use adaptive sleep (`local sleep = 1000`, drop to `0` only within proximity) or `lib.points` / `lib.zones`.".into()),
                    file_path: file_path.into(),
                    line: line_no,
                    col: 1,
                    end_col: line.len().max(1) + 1,
                });
            }
        }

        // 4. SQL string concatenation in a driver call.
        if let Some(&(col, end_col)) = sql_concat.get(&line_no) {
            diags.push(Diagnostic {
                code: "SEC001".into(),
                severity: "error".into(),
                category: "security".into(),
                message: "The SQL statement joins text with `..`. Check how its values are supplied.".into(),
                suggestion: Some("Use `?` placeholders for data and pass the values as separate driver parameters.".into()),
                file_path: file_path.into(),
                line: line_no,
                col,
                end_col,
            });
        }

        // 5. Security: Server NetEvent with sensitive money/item params without validation
        if context == "server" && RE_NET_EVENT_DEF.is_match(line) && RE_SENSITIVE_HANDLER.is_match(line) {
            let window_end = (idx + 10).min(lines.len());
            let body = lines[idx..window_end].join("\n");
            if !body.contains("type(") && !body.contains("tonumber(") && !body.contains("if not ") {
                diags.push(Diagnostic {
                    code: "SEC002".into(),
                    severity: "warning".into(),
                    category: "security".into(),
                    message: "Server NetEvent accepts sensitive numeric/item parameter without visible type/bounds validation.".into(),
                    suggestion: Some("Validate `local src = source`, check `type(amount) == 'number' and amount > 0`, and compute prices/rewards server-side.".into()),
                    file_path: file_path.into(),
                    line: line_no,
                    col: 1,
                    end_col: line.len().max(1) + 1,
                });
            }
        }

        // 6. StateBag nested mutation
        if let Some(m) = RE_STATEBAG_NESTED.find(line) {
            diags.push(Diagnostic {
                code: "STATEBAG001".into(),
                severity: "warning".into(),
                category: "idiom".into(),
                message: "Nested table mutation on a StateBag does not trigger OneSync replication.".into(),
                suggestion: Some("Assign a flat key (`state['pos:x'] = ...`) or reassign the top-level key via `state:set('key', tbl, true)`.".into()),
                file_path: file_path.into(),
                line: line_no,
                col: m.start() + 1,
                end_col: m.end() + 1,
            });
        }

        // 7. GetHashKey("literal") -> compile-time backtick hash
        if let Some(cap) = RE_GET_HASH_KEY.captures(line) {
            if let (Some(full), Some(lit)) = (cap.get(0), cap.get(1)) {
                diags.push(Diagnostic {
                    code: "PERF001".into(),
                    severity: "info".into(),
                    category: "idiom".into(),
                    message: format!("`GetHashKey('{}')` evaluates at runtime; Lua 5.4 supports zero-cost compile-time backtick hashes.", lit.as_str()),
                    suggestion: Some(format!("Replace with `` `{}` ``.", lit.as_str())),
                    file_path: file_path.into(),
                    line: line_no,
                    col: full.start() + 1,
                    end_col: full.end() + 1,
                });
            }
        }

        // 8. Legacy VORP / RedEM init patterns
        if let Some(m) = RE_LEGACY_VORP.find(line) {
            diags.push(Diagnostic {
                code: "LEGACY001".into(),
                severity: "info".into(),
                category: "idiom".into(),
                message: "Legacy VORP `TriggerEvent('getCore')` pattern detected.".into(),
                suggestion: Some("Prefer modern export: `local VORPcore = exports.vorp_core:GetCore()`.".into()),
                file_path: file_path.into(),
                line: line_no,
                col: m.start() + 1,
                end_col: m.end() + 1,
            });
        }
        if let Some(m) = RE_LEGACY_REDEM.find(line) {
            diags.push(Diagnostic {
                code: "LEGACY002".into(),
                severity: "info".into(),
                category: "idiom".into(),
                message: "Legacy RedEM `redemrp:getPlayerFromId` callback detected.".into(),
                suggestion: Some("Prefer RedEM:RP 2023 Reboot export: `local RedEM = exports['redem_roleplay']:RedEM(); local Player = RedEM.GetPlayer(source)`.".into()),
                file_path: file_path.into(),
                line: line_no,
                col: m.start() + 1,
                end_col: m.end() + 1,
            });
        }

        // 9. kibook folder rename pitfall
        if let Some(cap) = RE_KIBOOK_PATH.captures(line) {
            if let Some(m) = cap.get(0) {
                diags.push(Diagnostic {
                    code: "KIBOOK001".into(),
                    severity: "warning".into(),
                    category: "manifest".into(),
                    message: format!("kibook resource path `{}` should usually omit the `redm-` prefix (`@uiprompt/` or `@uifeed/`).", m.as_str()),
                    suggestion: Some("Rename the resource folder to `uiprompt` or `uifeed` and update the `@` path.".into()),
                    file_path: file_path.into(),
                    line: line_no,
                    col: m.start() + 1,
                    end_col: m.end() + 1,
                });
            }
        }
    }

    diags
}

/// Scan an entire RedM server or resource workspace: detect frameworks, map resources, build
/// the cross-resource Event/Export/RPC graph, and aggregate diagnostics.
pub fn analyze_workspace(
    root: &Path,
    redlookup: Option<&RedLookupEngine>,
) -> WorkspaceAnalysis {
    let mut resources: Vec<ResourceInfo> = Vec::new();
    let mut events: Vec<EventNode> = Vec::new();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut fw_map: BTreeMap<String, (&'static str, Vec<String>)> = BTreeMap::new();
    let mut total_files = 0usize;
    let mut symbols = vec![];
    let mut versions = BTreeMap::new();
    let mut previous = redlookup.map(|r| index::Index::load(root, &r.meta("data_version").unwrap_or_default())).unwrap_or_default();
    let mut cache = index::Index {key: previous.key.clone(), ..Default::default()};
    let mut changed = false;

    // 1. Discover resources via fxmanifest.lua
    let mut resource_roots: Vec<(String, PathBuf, Option<String>)> = Vec::new();
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !is_ignored_dir(e.file_name().to_string_lossy().as_ref()))
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file() {
            total_files += 1;
            let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if fname == "fxmanifest.lua" || fname == "__resource.lua" {
                if let Some(res_dir) = entry.path().parent() {
                    let res_name = res_dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "root".into());
                    let category = res_dir
                        .parent()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .filter(|n| n.starts_with('[') && n.ends_with(']'));
                    resource_roots.push((res_name, res_dir.to_path_buf(), category));
                }
            }
        }
    }

    resource_roots.sort_by(|a,b|a.1.cmp(&b.1));
    resource_roots.dedup_by(|a,b|a.1==b.1);
    let resource_paths:BTreeSet<_>=resource_roots.iter().map(|(_,dir,_)|dir.clone()).collect();
    let plain_folder=resource_roots.is_empty() && !root.join("server.cfg").exists();
    if plain_folder { resource_roots.push((String::new(),root.to_owned(),None)); }

    // 2. Inspect each resource
    for (res_name, res_dir, category) in &resource_roots {
        let lower_name = res_name.to_ascii_lowercase();
        record_framework(&mut fw_map, &lower_name, res_name);

        let manifest_path = res_dir.join("fxmanifest.lua");
        let manifest_content = fs::read_to_string(&manifest_path).or_else(|_| fs::read_to_string(res_dir.join("__resource.lua"))).unwrap_or_default();
        let game = if manifest_content.contains("'rdr3'") || manifest_content.contains("\"rdr3\"") {
            Some("rdr3".into())
        } else if manifest_content.contains("'gta5'") || manifest_content.contains("\"gta5\"") {
            Some("gta5".into())
        } else {
            None
        };
        let has_rdr3_warning = manifest_content.contains("rdr3_warning");
        let lua54 = manifest_content.contains("lua54");
        let has_nui = manifest_content.contains("ui_page");
        let has_stream = res_dir.join("stream").is_dir();

        let mut file_count = 0usize;
        let (deps, version) = index::manifest(&manifest_content);
        if let Some(v) = version { versions.insert(res_name.clone(), v); }

        // Scan Lua files inside this resource (cap diagnostics per workspace for responsiveness)
        for file_entry in WalkDir::new(res_dir)
            .into_iter()
            .filter_entry(|e| (e.depth()==0 || !resource_paths.contains(e.path())) && !is_ignored_dir(e.file_name().to_string_lossy().as_ref()))
            .filter_map(|e| e.ok())
        {
            if !file_entry.file_type().is_file() {
                continue;
            }
            file_count += 1;
            let p = file_entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(ext,"lua"|"sql") { continue; }
            let Ok(meta) = file_entry.metadata() else { continue };
            if meta.len() > 300_000 { continue; }
            let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            let path = p.to_string_lossy().to_string();
            let facts = match previous.files.remove(&path) {
                Some(f) if modified > 0 && f.modified == modified && f.size == meta.len() => f,
                _ => {
                    let Ok(content) = fs::read_to_string(p) else { continue };
                    changed = true;
                    let mut f = index::parse(&content, &path, res_name, ext=="lua", redlookup);
                    f.size = meta.len();
                    f.modified = modified;
                    f
                }
            };
            events.extend(facts.events.iter().cloned());
            symbols.extend(facts.symbols.iter().cloned());
            diagnostics.extend(facts.diagnostics.iter().cloned());
            cache.files.insert(path, facts);
        }

        if plain_folder { continue; }
        resources.push(ResourceInfo {
            name: res_name.clone(),
            path: res_dir.to_string_lossy().to_string(),
            category: category.clone(),
            game,
            has_rdr3_warning,
            lua54,
            has_nui,
            has_stream,
            dependencies: deps,
            file_count,
        });
    }

    changed |= previous.versions!=versions;
    cache.versions=versions.clone();
    if redlookup.is_some() { cache.publish(changed || !previous.files.is_empty()); }
    resources.sort_by(|a, b| a.name.cmp(&b.name));

    let frameworks = fw_map
        .into_iter()
        .map(|(id, (label, mut res_list))| {
            res_list.sort();
            res_list.dedup();
            FrameworkBadge {
                id,
                label: label.to_string(),
                version_hint: res_list.iter().find_map(|name| versions.get(name).cloned()),
                resources: res_list,
            }
        })
        .collect();

    let (workspace_kind, parent_server_root) = classify_workspace_root(root);

    WorkspaceAnalysis {
        root_path: root.to_string_lossy().to_string(),
        workspace_kind: workspace_kind.to_string(),
        parent_server_root,
        frameworks,
        resources,
        events,
        diagnostics,
        total_files,
        symbols,
    }
}

fn extract_events(
    content: &str,
    resource: &str,
    file_path: &str,
    context: &str,
    out: &mut Vec<EventNode>,
) {
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("--") {
            continue;
        }
        let line_no = idx + 1;
        for (re, kind) in [
            (&*RE_NET_EVENT_DEF, "register"),
            (&*RE_TRIGGER_SERVER, "trigger_server"),
            (&*RE_TRIGGER_CLIENT, "trigger_client"),
            (&*RE_TRIGGER_LOCAL, "trigger_local"),
            (&*RE_RPC_REGISTER, "rpc_register"),
            (&*RE_RPC_CALL, "rpc_call"),
            (&*RE_EXPORT_DEF, "export"),
        ] {
            for cap in re.captures_iter(line) {
                if let Some(name) = cap.get(1) {
                    out.push(EventNode {
                        name: name.as_str().to_string(),
                        kind: kind.to_string(),
                        resource: resource.to_string(),
                        file_path: file_path.to_string(),
                        line: line_no,
                        context: context.to_string(),
                    });
                }
            }
        }
    }
}

fn record_framework(
    map: &mut BTreeMap<String, (&'static str, Vec<String>)>,
    lower_name: &str,
    orig_name: &str,
) {
    let hit: Option<(&str, &'static str)> = if lower_name.starts_with("feather-") || lower_name == "feather" {
        Some(("feather", "Feather Framework"))
    } else if lower_name.starts_with("vorp_") || lower_name.starts_with("vorp-") {
        Some(("vorp", "VORP Core"))
    } else if lower_name.starts_with("bcc-") || lower_name.starts_with("bcc_") {
        Some(("bcc", "BCC Scripts"))
    } else if lower_name.starts_with("rsg-") || lower_name.starts_with("rsg_") {
        Some(("rsg", "RSG-Core"))
    } else if lower_name.starts_with("redem") {
        Some(("redem", "RedEM:RP"))
    } else if lower_name == "jo_libs" || lower_name.starts_with("kd_") {
        Some(("jo_libs", "jo_libs"))
    } else if matches!(
        lower_name,
        "uiprompt" | "redm-uiprompt" | "uifeed" | "redm-uifeed" | "spooner" | "redm-interactions" | "httpmanager" | "pmms"
    ) {
        Some(("kibook", "kibook Suite"))
    } else if lower_name == "oxmysql" || lower_name == "ox_lib" {
        Some(("ox", "Overextended"))
    } else {
        None
    };

    if let Some((id, label)) = hit {
        map.entry(id.to_string())
            .or_insert_with(|| (label, Vec::new()))
            .1
            .push(orig_name.to_string());
    }
}

fn is_ignored_dir(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | ".git" | ".scout" | "target" | "dist" | ".nuxt" | ".vite" | "cache" | ".cache" | "raw_corpus"
    )
}

use std::path::PathBuf;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_sql_statements_from_bound_values_varargs_and_examples() {
        for src in [
            "return MySQL.query.await(sql, {...})",
            "DB.query('SELECT 1', first .. last)",
            "MySQL.insert.await([[INSERT INTO title VALUES ('a..b')]], {})",
            "--[[\r\n DB.query('SELECT ' .. name)\r\n]]",
            "example=\"MySQL.query('SELECT ' .. name)\"",
            "MySQL.query('SELECT 1') -- a .. b",
            "FeatherDB.query(sql, binding) print(a .. b)",
        ] {
            assert!(sql_concatenation(src).is_empty(), "{src}");
        }
        for src in [
            "MySQL.query.await('SELECT ' .. field)",
            "DB.query(\r\n  'SELECT x, y FROM t WHERE x=' .. field, value)",
            "FeatherDB.exec([[UPDATE t SET x=]] .. field)",
            "exports.oxmysql:execute('SELECT ' .. field)",
            "MySQL.query(sql, {...}) MySQL.update('UPDATE ' .. name)",
        ] {
            assert_eq!(sql_concatenation(src).len(), 1, "{src}");
        }
        let source = "local name='é\\n'\r\nlocal a=[=[\nvalue]=] DB.query('SELECT ' .. field)";
        let masked = formatter::lua_code_mask(source);
        assert_eq!(masked.len(), source.len());
        assert_eq!(masked.find("DB.query"), source.find("DB.query"));
        assert_eq!(sql_concatenation(source).get(&3).unwrap().0, 10);
    }

    #[test]
    fn catches_redm_manifest_security_and_resmon_issues() {
        let bad_manifest = "fx_version 'cerulean'\ngame 'rdr3'\nclient_scripts { 'client.lua' }\n";
        let diags = lint_lua_content("my_res/fxmanifest.lua", bad_manifest, "manifest", None);
        assert!(diags.iter().any(|d| d.code == "REDM001"));
        assert!(diags.iter().any(|d| d.code == "REDM002"));

        let bad_server = r#"
RegisterNetEvent('shop:buy', function(amount)
    MySQL.query('SELECT * FROM items WHERE id = ' .. amount)
end)
"#;
        let sdiags = lint_lua_content("my_res/server/main.lua", bad_server, "server", None);
        assert!(sdiags.iter().any(|d| d.code == "SEC001"));
        assert!(sdiags.iter().any(|d| d.code == "SEC002"));

        let bad_client = r#"
CreateThread(function()
    local p = UiPromptRegisterBegin()
    while true do
        Wait(0)
        local dist = #(GetEntityCoords(PlayerPedId()) - vector3(0,0,0))
    end
end)
"#;
        let cdiags = lint_lua_content("my_res/client/main.lua", bad_client, "client", None);
        assert!(cdiags.iter().any(|d| d.code == "RESMON001"));
        assert!(cdiags.iter().any(|d| d.code == "LIFECYCLE001"));
    }

    #[test]
    fn catches_lua54_syntax_errors() {
        let broken = "local x = 10\nif x > 5 then\n    print('missing end')\n";
        let diags = lint_lua_content("my_res/client/broken.lua", broken, "client", None);
        assert!(
            diags.iter().any(|d| d.code == "LUA001" && d.severity == "error"),
            "expected LUA001 syntax error, got {:?}",
            diags
        );
    }

    #[test]
    fn detects_feather_inside_a_grouped_server_resource() {
        let workspace = tempfile::tempdir().unwrap();
        let folder = workspace.path().join("resources").join("[core]").join("feather-core");
        fs::create_dir_all(&folder).unwrap();
        fs::write(workspace.path().join("server.cfg"), "ensure feather-core\n").unwrap();
        fs::write(folder.join("fxmanifest.lua"), "fx_version 'cerulean'\ngame 'rdr3'\n").unwrap();
        let analysis = analyze_workspace(workspace.path(), None);
        assert!(analysis.resources.iter().any(|r| r.name == "feather-core"));
        assert!(analysis.frameworks.iter().any(|f| f.id == "feather"));
    }

    #[test]
    fn classifies_single_resource_inside_server_and_finds_parent_server() {
        let root = std::env::temp_dir().join(format!("scout_ws_nested_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let server_dir = root.join("server-data");
        let res_dir = server_dir.join("resources").join("[local]").join("my_script");
        fs::create_dir_all(&res_dir).unwrap();
        fs::write(server_dir.join("server.cfg"), "sv_hostname \"Test\"\n").unwrap();
        fs::write(res_dir.join("fxmanifest.lua"), "fx_version 'cerulean'\ngame 'rdr3'\n").unwrap();

        let (kind, parent) = classify_workspace_root(&res_dir);
        assert_eq!(kind, "resource");
        assert_eq!(parent.as_deref(), Some(server_dir.to_string_lossy().as_ref()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn classifies_standalone_resource_without_parent_server() {
        let root = std::env::temp_dir().join(format!("scout_ws_standalone_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("fxmanifest.lua"), "fx_version 'cerulean'\ngame 'rdr3'\n").unwrap();

        let (kind, parent) = classify_workspace_root(&root);
        assert_eq!(kind, "resource");
        assert!(parent.is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn classifies_server_root_and_plain_folder() {
        let root = std::env::temp_dir().join(format!("scout_ws_kinds_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let srv_cfg = root.join("srv_cfg");
        let srv_tx = root.join("srv_tx");
        let plain = root.join("plain");
        fs::create_dir_all(&srv_cfg).unwrap();
        fs::create_dir_all(srv_tx.join("txData").join("Base.base")).unwrap();
        fs::create_dir_all(&plain).unwrap();
        fs::write(srv_cfg.join("server.cfg"), "ensure chat\n").unwrap();
        fs::write(srv_tx.join("txData").join("Base.base").join("server.cfg"), "ensure chat\n").unwrap();

        assert_eq!(classify_workspace_root(&srv_cfg), ("server", None));
        assert_eq!(classify_workspace_root(&srv_tx), ("server", None));
        assert_eq!(classify_workspace_root(&plain), ("folder", None));

        let _ = fs::remove_dir_all(&root);
    }
}
