use crate::analyzer::classify_file_context;
use crate::harness::checkpoints::CheckpointStore;
use anyhow::{bail, Context, Result};
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub context: Option<String>,
    pub children: Option<Vec<FileNode>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub file_path: String,
    pub file_name: String,
    pub line: usize,
    pub col: usize,
    pub preview: String,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaceResult {
    pub files_changed: usize,
    pub replacements: usize,
    pub changed_paths: Vec<String>,
    /// Files that matched but could not be changed (locked, read-only), with the reason.
    pub failed: Vec<ReplaceFailure>,
    /// One undo copy per changed file, so the whole replace can be undone.
    pub checkpoint_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaceFailure {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickFileEntry {
    pub name: String,
    pub path: String,
    pub rel_path: String,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScaffoldResult {
    pub resource_dir: String,
    pub entry_file: String,
    pub created_files: Vec<String>,
    /// The server.cfg that `ensure <name>` was added to, so the script starts with the server.
    #[serde(default)]
    pub added_to_server_cfg: Option<String>,
}

pub fn read_dir_tree(root: &Path, depth: usize) -> Result<Vec<FileNode>> {
    if depth == 0 {
        return Ok(Vec::new());
    }
    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in fs::read_dir(root)
        .with_context(|| format!("Failed to read directory {:?}", root))?
        .filter_map(|e| e.ok())
    {
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.as_str(),
            "node_modules" | ".git" | "target" | "dist" | ".nuxt" | "cache"
        ) {
            continue;
        }
        let path = entry.path();
        let path_str = path.to_string_lossy().to_string();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);

        if is_dir {
            let children = if depth > 1 {
                Some(read_dir_tree(&path, depth - 1).unwrap_or_default())
            } else {
                None
            };
            dirs.push(FileNode {
                name,
                path: path_str,
                is_dir: true,
                context: None,
                children,
            });
        } else {
            let ctx = classify_file_context(&path_str);
            files.push(FileNode {
                name,
                path: path_str,
                is_dir: false,
                context: Some(ctx),
                children: None,
            });
        }
    }

    dirs.sort_by_key(|a| a.name.to_lowercase());
    files.sort_by_key(|a| a.name.to_lowercase());
    dirs.extend(files);
    Ok(dirs)
}

/// Fast deep workspace file index for Ctrl+P Quick Open across large 100+ resource RedM servers.
pub fn list_all_workspace_files(root: &Path, limit: usize) -> Vec<QuickFileEntry> {
    let mut out = Vec::new();
    let root_norm = root.to_string_lossy().replace('\\', "/");
    let prefix = if root_norm.ends_with('/') {
        root_norm
    } else {
        format!("{}/", root_norm)
    };

    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            !matches!(
                n.as_ref(),
                "node_modules" | ".git" | ".scout" | "raw_corpus" | "target" | "dist" | ".nuxt" | "cache" | ".cache" | "stream"
            )
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let path_str = p.to_string_lossy().to_string();
        let norm = path_str.replace('\\', "/");
        let rel_path = norm
            .strip_prefix(&prefix)
            .unwrap_or(&norm)
            .to_string();
        let name = entry.file_name().to_string_lossy().to_string();
        let context = classify_file_context(&path_str);
        out.push(QuickFileEntry {
            name,
            path: path_str,
            rel_path,
            context,
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

pub fn read_text_file(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => bail!(
            "{} is not saved as UTF-8 text, so Scout IDE cannot open it without damaging it.              Save it again as UTF-8 in another editor first.",
            display_name(path)
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            bail!("{} was not found. It may have been moved or deleted.", path.display())
        }
        Err(e) => Err(e).with_context(|| format!("Could not read {}", path.display())),
    }
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// True when the file exists and holds bytes that are not UTF-8 text.
pub fn is_non_utf8_file(path: &Path) -> bool {
    path.is_file() && fs::read(path).map(|b| std::str::from_utf8(&b).is_err()).unwrap_or(false)
}

pub fn write_text_file(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    atomic_write(path, content.as_bytes())
}

pub(crate) fn atomic_write(path: &Path, content: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().context("Missing destination folder")?;
    if let Ok(meta) = fs::symlink_metadata(path) {
        if !meta.is_file() || meta.permissions().readonly() {
            bail!("{} is not a writable regular file", path.display());
        }
    }
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(content)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)
        .with_context(|| format!("Could not replace {}", path.display()))?;
    Ok(())
}

pub fn read_file_data_url(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("Failed to read binary {:?}", path))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    };
    Ok(format!("data:{};base64,{}", mime, encode_base64(&bytes)))
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3F) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 0x3F) as usize] as char } else { '=' });
    }
    out
}

pub fn create_new_file(path: &Path, initial_content: &str) -> Result<()> {
    if path.exists() {
        bail!("File already exists: {}", path.display());
    }
    use std::io::Write;
    let parent=path.parent().context("Missing destination folder")?;
    fs::create_dir_all(parent)?;
    let mut tmp=tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(initial_content.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path).map_err(|e|e.error).with_context(||format!("Could not create the new file {}",path.display()))?;
    Ok(())
}

pub fn create_new_folder(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("Failed to create folder {:?}", path))
}

pub fn rename_entry(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).with_context(|| format!("Failed to rename {:?} -> {:?}", from, to))
}

/// Delete for good. Only used when the user has been told there is no way back.
pub fn delete_entry(path: &Path) -> Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path).with_context(|| format!("Could not delete the folder {}", path.display()))
    } else {
        fs::remove_file(path).with_context(|| format!("Could not delete {}", path.display()))
    }
}

/// Move a file or folder to the Recycle Bin (Trash on macOS and Linux), so a mistaken
/// delete can be put back.
pub fn move_to_trash(path: &Path) -> Result<()> {
    if path.symlink_metadata().is_err() {
        bail!("{} was not found. It may already have been moved or deleted.", path.display());
    }
    trash::delete(path).map_err(|e| anyhow::anyhow!("Could not move {} to the Recycle Bin ({})", display_name(path), e))
}

pub fn reveal_in_os_explorer(path: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        let arg = format!("/select,{}", path.display());
        std::process::Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .with_context(|| format!("Failed revealing {:?}", path))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        let dir = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
        std::process::Command::new("xdg-open").arg(dir).spawn()?;
    }
    Ok(())
}

pub fn search_in_workspace(
    root: &Path,
    query: &str,
    max_hits: usize,
    case_sensitive: bool,
    use_regex: bool,
    file_filter: Option<&str>,
) -> Vec<SearchHit> {
    let raw_query = query.trim();
    if raw_query.len() < 2 {
        return Vec::new();
    }
    let pattern = if use_regex {
        raw_query.to_string()
    } else {
        regex::escape(raw_query)
    };
    let re = match RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
    {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    let filter_lc = file_filter
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut hits = Vec::new();
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_string_lossy().as_ref(),
                "node_modules" | ".git" | ".scout" | "raw_corpus" | "target" | "dist" | ".nuxt" | "cache" | "stream"
            )
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "lua" | "js" | "ts" | "vue" | "html" | "css" | "scss" | "json" | "cfg" | "sql" | "md"
        ) {
            continue;
        }
        let p_str = p.to_string_lossy().to_string();
        if let Some(ref flt) = filter_lc {
            let norm = p_str.replace('\\', "/").to_ascii_lowercase();
            let cleaned = flt.trim_start_matches('*');
            if !norm.contains(cleaned) {
                continue;
            }
        }
        if entry.metadata().map(|m| m.len()).unwrap_or(0) > 400_000 {
            continue;
        }
        if let Ok(content) = fs::read_to_string(p) {
            let f_name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let ctx = classify_file_context(&p_str);

            for (idx, line) in content.lines().enumerate() {
                if let Some(m) = re.find(line) {
                    hits.push(SearchHit {
                        file_path: p_str.clone(),
                        file_name: f_name.clone(),
                        line: idx + 1,
                        col: m.start() + 1,
                        preview: line.trim().chars().take(120).collect(),
                        context: ctx.clone(),
                    });
                    if hits.len() >= max_hits {
                        return hits;
                    }
                }
            }
        }
    }
    hits
}

// One argument per search option the Search panel offers; a struct would only move the list.
#[allow(clippy::too_many_arguments)]
pub fn replace_in_workspace(
    root: &Path,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
    use_regex: bool,
    file_filter: Option<&str>,
    target_file: Option<&str>,
    undo_copies: Option<&CheckpointStore>,
) -> Result<ReplaceResult> {
    let raw_query = query.trim();
    if raw_query.is_empty() {
        bail!("Search query cannot be empty.");
    }
    let pattern = if use_regex {
        raw_query.to_string()
    } else {
        regex::escape(raw_query)
    };
    let re = RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .with_context(|| "Invalid search pattern")?;

    let mut candidate_paths: Vec<PathBuf> = Vec::new();
    if let Some(single) = target_file {
        let p = PathBuf::from(single);
        if p.is_file() {
            candidate_paths.push(p);
        }
    } else {
        let filter_lc = file_filter
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                !matches!(
                    e.file_name().to_string_lossy().as_ref(),
                    "node_modules" | ".git" | ".scout" | "raw_corpus" | "target" | "dist" | ".nuxt" | "cache" | "stream"
                )
            })
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if !matches!(
                ext.as_str(),
                "lua" | "js" | "ts" | "vue" | "html" | "css" | "scss" | "json" | "cfg" | "sql" | "md"
            ) {
                continue;
            }
            if let Some(ref flt) = filter_lc {
                let norm = p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
                let cleaned = flt.trim_start_matches('*');
                if !norm.contains(cleaned) {
                    continue;
                }
            }
            if entry.metadata().map(|m| m.len()).unwrap_or(0) <= 400_000 {
                candidate_paths.push(p.to_path_buf());
            }
        }
    }

    let mut files_changed = 0usize;
    let mut replacements = 0usize;
    let mut changed_paths = Vec::new();
    let mut failed = Vec::new();
    let mut pending = Vec::new();

    // One file failing (locked by the server, read-only) must not hide what happened to the
    // others: every file is tried, and the result says which changed and which did not.
    for p in candidate_paths {
        // Files that are not UTF-8 text are left alone: rewriting them would damage them.
        let Ok(content) = fs::read_to_string(&p) else { continue };
        let count = re.find_iter(&content).count();
        if count == 0 {
            continue;
        }
        let updated = if use_regex {
            re.replace_all(&content, replacement).to_string()
        } else {
            re.replace_all(&content, regex::NoExpand(replacement)).to_string()
        };
        if updated == content {
            continue;
        }
        let path_text = p.to_string_lossy().to_string();
        if fs::metadata(&p)?.permissions().readonly() {
            failed.push(ReplaceFailure { path: path_text, reason: "File is read-only".into() });
            continue;
        }
        pending.push(crate::harness::checkpoints::FileEdit { path: path_text.clone(), expected: Some(content), content: updated });
        changed_paths.push(path_text);
        files_changed += 1;
        replacements += count;
    }
    let scratch = CheckpointStore::new();
    let checkpoint_ids = undo_copies.unwrap_or(&scratch).commit(pending, "replace_in_files")?
        .into_iter().map(|cp| cp.id).collect();

    Ok(ReplaceResult {
        files_changed,
        replacements,
        changed_paths,
        failed,
        checkpoint_ids,
    })
}

/// Beginner-proof Guided RedM Resource Generator:
/// Generates a clean, production-ready RedM resource with `rdr3_warning`, `lua54 'yes'`, `escrow_ignore`,
/// clean `onResourceStop` HMR teardown, and framework-idiomatic client/server/NUI boilerplate.
fn scaffold_resource_files(
    workspace_root: &Path,
    name: &str,
    framework: &str, // "feather" | "vorp" | "bcc" | "rsg" | "redem" | "jo_libs" | "standalone"
    template: &str,  // "interactive" | "nui" | "economy" | "stream"
) -> Result<ScaffoldResult> {
    let clean_name: String = name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    if clean_name.is_empty() {
        bail!("Resource name cannot be empty.");
    }

    let base_dir = if workspace_root.join("resources").is_dir() {
        workspace_root.join("resources").join("[local]")
    } else {
        workspace_root.to_path_buf()
    };
    let res_dir: PathBuf = base_dir.join(&clean_name);
    if res_dir.exists() {
        bail!("Resource folder already exists: {}", res_dir.display());
    }

    let mut created = Vec::new();
    let mut write_part = |rel: &str, body: &str| -> Result<String> {
        let full = res_dir.join(rel);
        write_text_file(&full, body)?;
        let s = full.to_string_lossy().to_string();
        created.push(s.clone());
        Ok(s)
    };

    if template == "stream" {
        fs::create_dir_all(res_dir.join("stream"))?;
        let manifest = format!(
            "fx_version 'cerulean'\ngame 'rdr3'\nrdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'\n\nthis_is_a_map 'yes'\n\nauthor 'Scout IDE Creator'\ndescription '{} — RedM Map & Prop Stream Resource'\nversion '1.0.0'\n\n-- Drop .ymap, .ytyp, .ydr, .ytd files inside stream/\n-- data_file 'DLC_ITYP_REQUEST' 'stream/your_props.ytyp'\n",
            clean_name
        );
        let entry = write_part("fxmanifest.lua", &manifest)?;
        return Ok(ScaffoldResult {
            resource_dir: res_dir.to_string_lossy().to_string(),
            entry_file: entry,
            created_files: created,
            added_to_server_cfg: None,
        });
    }

    let is_nui = template == "nui";
    let deps_block = match framework {
        "feather" => "    'feather-core',\n    'feather-menu',\n",
        "vorp" => "    'vorp_core',\n    'vorp_inventory',\n",
        "bcc" => "    'vorp_core',\n    'bcc-utils',\n    'feather-menu',\n",
        "rsg" => "    'rsg-core',\n    'rsg-inventory',\n",
        "redem" => "    'redem_roleplay',\n",
        "jo_libs" => "    'jo_libs',\n",
        _ => "",
    };

    let jo_shared = if framework == "jo_libs" {
        "    '@jo_libs/init.lua',\n"
    } else {
        ""
    };
    let jo_block = if framework == "jo_libs" {
        "\njo_libs {\n    'framework',\n    'menu',\n    'prompt',\n    'callback',\n}\n"
    } else {
        ""
    };

    // Only the legacy reward example keeps data in a database. Requiring oxmysql in the others
    // would stop them from starting on a server that does not have it.
    let uses_db = template == "economy";
    let db_script = if uses_db { "    '@oxmysql/lib/MySQL.lua',\n" } else { "" };
    let db_dep = if uses_db { "    'oxmysql',\n" } else { "" };

    let nui_block = if is_nui {
        "\nui_page 'web/index.html'\nfiles {\n    'web/index.html',\n    'web/style.css',\n    'web/app.js',\n}\n"
    } else {
        ""
    };

    let manifest = format!(
        "fx_version 'cerulean'\ngame 'rdr3'\nrdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'\n\nlua54 'yes'\n\nauthor 'Scout IDE Creator'\ndescription '{name} — Generated by Scout IDE'\nversion '1.0.0'\n\nshared_scripts {{\n{jo_shared}    'config.lua',\n}}\n\nclient_scripts {{\n    'client/main.lua',\n}}\n\nserver_scripts {{\n{db_script}    'server/main.lua',\n}}{nui_block}{jo_block}\ndependencies {{\n    '/onesync',\n{db_dep}{deps_block}}}\n\nescrow_ignore {{\n    'config.lua',\n}}\n",
        name = clean_name,
        jo_shared = jo_shared,
        nui_block = nui_block,
        jo_block = jo_block,
        db_script = db_script,
        db_dep = db_dep,
        deps_block = deps_block
    );
    write_part("fxmanifest.lua", &manifest)?;

    let config = format!(
        "-- {name} settings. Save this file and Live Reload restarts the script with the new values.\nConfig = {{\n    Debug = true,\n    PromptKey = 0x760A9C6F, -- [G] INPUT_INTERACT_OPTION1\n    BlipSprite = 'blip_saloon',\n    RewardAmount = 25,\n    Locations = {{\n        {{\n            name = 'Valentine Outpost',\n            coords = vector3(-365.4, 791.2, 116.1),\n            radius = 2.8,\n        }},\n    }},\n}}\n",
        name = clean_name
    );
    write_part("config.lua", &config)?;

    let server_lua = match framework {
        "feather" => format!(
            "-- {name} Server (Feather Framework — strict result contracts)\nlocal ready = exports['feather-core']:AwaitReady(10000)\nif not ready.ok then error(ready.message) end\n\nRegisterNetEvent('{name}:server:interact', function(locationIndex)\n    local src = source\n    if type(locationIndex) ~= 'number' or not Config.Locations[locationIndex] then return end\n\n    local session = exports['feather-core']:RequireSession(src)\n    if not session.ok then return end\n\n    print(('[%s] Character %s interacted at %s'):format('{name}', tostring(session.value.characterId), Config.Locations[locationIndex].name))\n    TriggerClientEvent('{name}:client:notify', src, 'Outpost supplies inspected!')\nend)\n",
            name = clean_name
        ),
        "vorp" | "bcc" => format!(
            "-- {name} Server (VORP Core — server-authoritative)\nlocal VORPcore = exports.vorp_core:GetCore()\n\nRegisterNetEvent('{name}:server:interact', function(locationIndex)\n    local src = source\n    if type(locationIndex) ~= 'number' or not Config.Locations[locationIndex] then return end\n\n    local User = VORPcore.getUser(src)\n    if not User then return end\n    local Character = User.getUsedCharacter\n\n    Character.addCurrency(0, Config.RewardAmount)\n    VORPcore.NotifyLeft(src, Config.Locations[locationIndex].name, ('Received $%d'):format(Config.RewardAmount), 'generic_textures', 'tick', 4000, 'COLOR_PURE_WHITE')\nend)\n",
            name = clean_name
        ),
        "rsg" => format!(
            "-- {name} Server (RSG-Core — server-authoritative)\nlocal RSGCore = exports['rsg-core']:GetCoreObject()\n\nRegisterNetEvent('{name}:server:interact', function(locationIndex)\n    local src = source\n    if type(locationIndex) ~= 'number' or not Config.Locations[locationIndex] then return end\n\n    local Player = RSGCore.Functions.GetPlayer(src)\n    if not Player then return end\n\n    RSGCore.Functions.Notify(src, 'Visited ' .. Config.Locations[locationIndex].name, 'success')\nend)\n",
            name = clean_name
        ),
        "redem" => format!(
            "-- {name} Server (RedEM:RP 2023 Reboot)\nlocal RedEM = exports['redem_roleplay']:RedEM()\n\nRegisterNetEvent('{name}:server:interact', function(locationIndex)\n    local src = source\n    if type(locationIndex) ~= 'number' or not Config.Locations[locationIndex] then return end\n    local Player = RedEM.GetPlayer(src)\n    if not Player then return end\n    print(('[%s] RedEM player %s interacted'):format('{name}', tostring(Player.identifier)))\nend)\n",
            name = clean_name
        ),
        _ => format!(
            "-- {name} Server (Server-Authoritative RedM)\nRegisterNetEvent('{name}:server:interact', function(locationIndex)\n    local src = source\n    if type(locationIndex) ~= 'number' or not Config.Locations[locationIndex] then return end\n    print(('[%s] Player %d interacted at %s'):format('{name}', src, Config.Locations[locationIndex].name))\n    TriggerClientEvent('{name}:client:notify', src, 'Interacted with ' .. Config.Locations[locationIndex].name)\nend)\n",
            name = clean_name
        ),
    };
    write_part("server/main.lua", &server_lua)?;

    let client_lua = if is_nui {
        format!(
            "-- {name} Client (Live NUI + Zero-Relog HMR Cleanup)\nlocal nuiOpen = false\n\nlocal function setNuiOpen(state)\n    nuiOpen = state\n    SetNuiFocus(state, state)\n    SendNUIMessage({{\n        action = state and 'open' or 'close',\n        title = '{name}',\n        locations = Config.Locations,\n    }})\nend\n\nRegisterNUICallback('close', function(_, cb)\n    setNuiOpen(false)\n    cb({{ ok = true }})\nend)\n\nRegisterNUICallback('claim', function(data, cb)\n    TriggerServerEvent('{name}:server:interact', tonumber(data.index) or 1)\n    cb({{ ok = true }})\nend)\n\nRegisterCommand('{name}', function()\n    setNuiOpen(not nuiOpen)\nend, false)\n\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    SetNuiFocus(false, false)\nend)\n",
            name = clean_name
        )
    } else {
        format!(
            "-- {name} Client (Adaptive 0.00ms Idle Loop + Clean HMR Teardown)\nlocal blips = {{}}\nlocal promptHandle = nil\n\nlocal function spawnBlips()\n    for _, loc in ipairs(Config.Locations) do\n        local blip = BlipAddForCoords(1664425300, loc.coords.x, loc.coords.y, loc.coords.z)\n        SetBlipSprite(blip, `blip_saloon`, true)\n        table.insert(blips, blip)\n    end\nend\n\nCreateThread(function()\n    spawnBlips()\n    promptHandle = Citizen.InvokeNative(0x04F97DE45A519419) -- UiPromptRegisterBegin\n    UiPromptSetControlAction(promptHandle, Config.PromptKey)\n    UiPromptSetText(promptHandle, CreateVarString(10, 'LITERAL_STRING', 'Interact'))\n    UiPromptSetHoldMode(promptHandle, true)\n    UiPromptRegisterEnd(promptHandle)\n\n    while true do\n        local sleep = 1000\n        local pedCoords = GetEntityCoords(PlayerPedId())\n        for idx, loc in ipairs(Config.Locations) do\n            local dist = #(pedCoords - loc.coords)\n            if dist < loc.radius then\n                sleep = 0\n                if UiPromptHasHoldModeCompleted(promptHandle) then\n                    TriggerServerEvent('{name}:server:interact', idx)\n                    Wait(800)\n                end\n            end\n        end\n        Wait(sleep)\n    end\nend)\n\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    if promptHandle then UiPromptDelete(promptHandle) end\n    for _, b in ipairs(blips) do\n        if DoesBlipExist(b) then RemoveBlip(b) end\n    end\nend)\n",
            name = clean_name
        )
    };
    let entry_file = write_part("client/main.lua", &client_lua)?;

    if is_nui {
        let html = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"UTF-8\" />\n  <title>{name}</title>\n  <link rel=\"stylesheet\" href=\"style.css\" />\n</head>\n<body>\n  <div id=\"panel\" class=\"panel\">\n    <header>\n      <h1>{name}</h1>\n      <button id=\"closeBtn\">ESC</button>\n    </header>\n    <p class=\"subtitle\">Frontier ledger &amp; outpost dispatch</p>\n    <div id=\"list\" class=\"list\"></div>\n  </div>\n  <script src=\"app.js\"></script>\n</body>\n</html>\n",
            name = clean_name
        );
        let css = "body { margin: 0; font-family: Georgia, serif; background: transparent; color: #f4ede1; display: grid; place-items: center; height: 100vh; }\n.panel { width: 380px; background: rgba(18, 17, 16, 0.94); border: 1px solid #e76b6b66; border-radius: 12px; padding: 18px; box-shadow: 0 20px 50px rgba(0,0,0,0.6); }\nheader { display: flex; justify-content: space-between; align-items: center; }\nh1 { margin: 0; font-size: 20px; color: #e76b6b; }\nbutton { background: #26231f; color: #ede8e1; border: 1px solid #3a3631; border-radius: 6px; padding: 6px 12px; cursor: pointer; }\nbutton:hover { border-color: #e76b6b; }\n.subtitle { color: #a39e95; font-size: 13px; margin: 6px 0 14px; }\n.list { display: flex; flex-direction: column; gap: 8px; }\n.row { display: flex; justify-content: space-between; align-items: center; padding: 10px; border-radius: 8px; background: #1b1a18; border: 1px solid #2a2825; }\n";
        let js = "const listEl = document.getElementById('list');\nconst panel = document.getElementById('panel');\nconst resName = typeof GetParentResourceName === 'function' ? GetParentResourceName() : 'preview';\n\nfunction render(locations) {\n  listEl.innerHTML = '';\n  (locations || [{ name: 'Valentine Outpost' }]).forEach((loc, i) => {\n    const row = document.createElement('div');\n    row.className = 'row';\n    row.innerHTML = `<span>${loc.name}</span><button>Claim</button>`;\n    row.querySelector('button').onclick = () => {\n      fetch(`https://${resName}/claim`, { method: 'POST', body: JSON.stringify({ index: i + 1 }) });\n    };\n    listEl.appendChild(row);\n  });\n}\n\nwindow.addEventListener('message', (ev) => {\n  const d = ev.data || {};\n  if (d.action === 'open') { panel.style.display = 'block'; render(d.locations); }\n  if (d.action === 'close') { panel.style.display = 'none'; }\n});\n\ndocument.getElementById('closeBtn').onclick = () => {\n  fetch(`https://${resName}/close`, { method: 'POST', body: '{}' });\n};\n\nrender([{ name: 'Valentine Outpost' }, { name: 'Blackwater Dock' }]);\n";
        write_part("web/index.html", &html)?;
        write_part("web/style.css", css)?;
        write_part("web/app.js", js)?;
    }

    Ok(ScaffoldResult {
        resource_dir: res_dir.to_string_lossy().to_string(),
        entry_file,
        created_files: created,
        added_to_server_cfg: None,
    })
}

/// Create only the files. Enabling the resource is a separate, reviewable action.
pub fn scaffold_redm_resource(
    workspace_root: &Path,
    name: &str,
    framework: &str,
    template: &str,
) -> Result<ScaffoldResult> {
    scaffold_resource_files(workspace_root, name, framework, template)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scout_ws_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_the_shop_starter_needs_a_database() {
        let dir = temp_dir("scaffold_db");
        fs::create_dir_all(dir.join("resources")).unwrap();
        for (name, template) in [("blip", "interactive"), ("hud", "nui"), ("shop", "economy")] {
            let made = scaffold_redm_resource(&dir, name, "standalone", template).unwrap();
            assert!(made.resource_dir.contains("[local]"), "{}", made.resource_dir);
            let manifest = fs::read_to_string(Path::new(&made.resource_dir).join("fxmanifest.lua")).unwrap();
            let wants_db = template == "economy";
            assert_eq!(manifest.contains("@oxmysql/lib/MySQL.lua"), wants_db, "{template}:\n{manifest}");
            assert_eq!(manifest.contains("    'oxmysql',"), wants_db, "{template}:\n{manifest}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_resource_does_not_modify_the_running_server() {
        let dir = temp_dir("scaffold_cfg");
        fs::create_dir_all(dir.join("resources")).unwrap();
        fs::write(dir.join("server.cfg"), "ensure chat\n").unwrap();

        let made = scaffold_redm_resource(&dir, "Wild West Show", "standalone", "interactive").unwrap();
        assert!(made.added_to_server_cfg.is_none());
        assert_eq!(fs::read_to_string(dir.join("server.cfg")).unwrap(),"ensure chat\n");

        // Already listed: left alone.
        fs::write(dir.join("server.cfg"), "ensure chat\nensure camp\n").unwrap();
        let again = scaffold_redm_resource(&dir, "camp", "standalone", "interactive").unwrap();
        assert!(again.added_to_server_cfg.is_none());
        assert_eq!(fs::read_to_string(dir.join("server.cfg")).unwrap(), "ensure chat\nensure camp\n");

        // A single resource folder, not a server: no server.cfg is touched.
        let solo = temp_dir("scaffold_solo");
        let made = scaffold_redm_resource(&solo, "solo", "standalone", "interactive").unwrap();
        assert!(made.added_to_server_cfg.is_none());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&solo);
    }

    #[test]
    fn all_801_replacements_are_retained_and_conflicts_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..801 { fs::write(dir.path().join(format!("{i}.lua")), "before").unwrap(); }
        let store = CheckpointStore::new();
        let res = replace_in_workspace(dir.path(), "before", "after", true, false, None, None, Some(&store)).unwrap();
        assert_eq!(res.checkpoint_ids.len(), 801);
        assert_eq!(store.list().len(), 801);
        let changed = dir.path().join("100.lua");
        fs::write(&changed, "manual").unwrap();
        let undo = store.revert_batch(&res.checkpoint_ids);
        assert_eq!(undo.restored.len(), 800);
        assert_eq!(undo.failed.len(), 1);
        assert_eq!(fs::read_to_string(changed).unwrap(), "manual");
    }

    #[test]
    fn replace_all_can_be_undone_in_full() {
        let dir = temp_dir("replace");
        fs::write(dir.join("a.lua"), "local Foo = 1\nprint(Foo)\n").unwrap();
        fs::write(dir.join("b.lua"), "print(Foo)\n").unwrap();
        fs::write(dir.join("c.lua"), "print('untouched')\n").unwrap();

        let store = CheckpointStore::new();
        let result = replace_in_workspace(&dir, "Foo", "Bar", true, false, None, None, Some(&store)).unwrap();
        assert_eq!(result.files_changed, 2);
        assert_eq!(result.replacements, 3);
        assert_eq!(result.checkpoint_ids.len(), 2);
        assert!(result.failed.is_empty());
        assert_eq!(fs::read_to_string(dir.join("a.lua")).unwrap(), "local Bar = 1\nprint(Bar)\n");

        for id in result.checkpoint_ids.iter().rev() {
            store.revert(id).unwrap();
        }
        assert_eq!(fs::read_to_string(dir.join("a.lua")).unwrap(), "local Foo = 1\nprint(Foo)\n");
        assert_eq!(fs::read_to_string(dir.join("b.lua")).unwrap(), "print(Foo)\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_all_reports_a_file_it_could_not_change_and_still_does_the_rest() {
        let dir = temp_dir("replace_locked");
        fs::write(dir.join("a.lua"), "print(Foo)\n").unwrap();
        fs::write(dir.join("locked.lua"), "print(Foo)\n").unwrap();
        let mut perms = fs::metadata(dir.join("locked.lua")).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(dir.join("locked.lua"), perms).unwrap();

        let result = replace_in_workspace(&dir, "Foo", "Bar", true, false, None, None, None).unwrap();
        assert_eq!(result.files_changed, 1);
        assert_eq!(result.failed.len(), 1);
        assert!(result.failed[0].path.ends_with("locked.lua"));
        assert_eq!(fs::read_to_string(dir.join("a.lua")).unwrap(), "print(Bar)\n");
        assert_eq!(fs::read_to_string(dir.join("locked.lua")).unwrap(), "print(Foo)\n");

        let mut perms = fs::metadata(dir.join("locked.lua")).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(dir.join("locked.lua"), perms).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_utf8_is_refused_with_a_clear_reason() {
        let dir = temp_dir("latin1");
        let path = dir.join("old.lua");
        fs::write(&path, b"-- caf\xE9\n").unwrap();
        assert!(is_non_utf8_file(&path));
        let err = format!("{:#}", read_text_file(&path).unwrap_err());
        assert!(err.contains("UTF-8"), "{err}");
        let missing = format!("{:#}", read_text_file(&dir.join("nope.lua")).unwrap_err());
        assert!(missing.contains("not found"), "{missing}");
        let _ = fs::remove_dir_all(&dir);
    }
}
