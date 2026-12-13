//! Turns attached files, folders and whole resources into compact context for the model.
//!
//! The chat panel sends only paths. The pack is built here when the message is sent, so it
//! is always the text on disk now, and it is held to a size budget for the whole message:
//! the most useful files go in whole (the manifest, config, then Lua), everything else is
//! listed by path so Scout can read it with `read_file` when it needs it. Images, models,
//! audio and other binary files are listed, never inlined.

use super::paths::{resolve_in_workspace, Access};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Folders that never hold anything worth sending (dependencies, build output, game assets, app state).
const SKIP_DIRS: &[&str] = &[
    "node_modules", ".git", "target", "dist", "stream", ".scout", ".claude", ".agents",
    "_scout_releases", "cache", ".cache", ".venv", "__pycache__", ".idea", ".vscode",
];

/// Extensions that are never text a model can use.
const BINARY_EXT: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "ico", "bmp", "tga", "dds", "psd", "svgz", "ttf", "otf",
    "woff", "woff2", "eot", "mp3", "ogg", "wav", "flac", "mp4", "webm", "ytd", "ydr", "yft", "ymap",
    "ytyp", "ycd", "ybn", "ynv", "awc", "rpf", "rel", "dat151", "zip", "7z", "rar", "gz", "tar",
    "exe", "dll", "so", "dylib", "pdb", "db", "sqlite", "sqlite3", "bin", "pak", "lock", "map",
];

/// Larger text files are listed, not inlined (minified bundles, data dumps).
const MAX_INLINE_FILE_BYTES: u64 = 192 * 1024;
/// At most this many paths are listed per attachment.
const MAX_LISTED_FILES: usize = 300;
/// A folder walk stops after this many files.
const MAX_WALK_FILES: usize = 5000;

struct Candidate {
    abs: PathBuf,
    rel: String,
    bytes: u64,
    text_like: bool,
}

/// What the chat panel shows on an attachment before it is sent.
#[derive(Debug, Clone, Serialize)]
pub struct ContextPackInfo {
    /// Every file the attachment covers.
    pub files: usize,
    /// Files that could be sent as text.
    pub text_files: usize,
    /// Their combined size in bytes (about four bytes per token).
    pub text_bytes: u64,
    /// True when the walk stopped early because the folder is very large.
    pub capped: bool,
}

pub struct ContextPack {
    pub text: String,
    pub files_total: usize,
    pub files_inlined: usize,
}

fn rel_of(root: Option<&str>, abs: &Path) -> String {
    let shown = root
        .and_then(|r| abs.strip_prefix(Path::new(r.trim())).ok())
        .unwrap_or(abs)
        .to_string_lossy()
        .replace('\\', "/");
    shown.trim_start_matches('/').to_string()
}

fn is_text_like(path: &Path, bytes: u64) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    bytes <= MAX_INLINE_FILE_BYTES && !BINARY_EXT.contains(&ext.as_str())
}

/// Lower comes first: what a scripter (and the model) needs to understand a resource.
fn priority(rel: &str) -> u8 {
    let l = rel.to_ascii_lowercase();
    let name = l.rsplit('/').next().unwrap_or(&l);
    let in_dir = |d: &str| l.starts_with(&format!("{d}/")) || l.contains(&format!("/{d}/"));
    if name == "fxmanifest.lua" || name == "__resource.lua" {
        0
    } else if in_dir("locales") || in_dir("locale") || in_dir("languages") || in_dir("lang") {
        7 // translations: long and rarely what the question is about
    } else if name.starts_with("config") || in_dir("config") {
        1
    } else if l.ends_with(".lua") && (in_dir("shared") || name.starts_with("shared")) {
        2
    } else if l.ends_with(".lua") {
        3
    } else if l.ends_with(".sql") {
        4
    } else if [".html", ".js", ".ts", ".css", ".vue", ".json"].iter().any(|e| l.ends_with(e)) {
        if name.ends_with(".min.js") || name.ends_with(".min.css") || name == "package-lock.json" {
            8
        } else {
            5
        }
    } else if [".md", ".txt", ".cfg", ".yml", ".yaml", ".toml", ".xml", ".meta"].iter().any(|e| l.ends_with(e)) {
        6
    } else {
        8
    }
}

/// Every file the given paths cover, inside the open folder, without duplicates.
/// A path that cannot be used comes back in the second list with the reason.
fn collect(root: Option<&str>, paths: &[String]) -> (Vec<Candidate>, Vec<String>, bool) {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    let mut capped = false;

    let mut push = |abs: PathBuf, bytes: u64, out: &mut Vec<Candidate>| {
        let rel = rel_of(root, &abs);
        if seen.insert(rel.to_ascii_lowercase()) {
            let text_like = is_text_like(&abs, bytes);
            out.push(Candidate { abs, rel, bytes, text_like });
        }
    };

    for raw in paths {
        let abs = match resolve_in_workspace(root, raw, Access::Read) {
            Ok(p) => p,
            Err(e) => {
                problems.push(format!("{raw}: {e}"));
                continue;
            }
        };
        let meta = match fs::metadata(&abs) {
            Ok(m) => m,
            Err(_) => {
                problems.push(format!("{}: not found", rel_of(root, &abs)));
                continue;
            }
        };
        if meta.is_file() {
            push(abs, meta.len(), &mut out);
            continue;
        }
        for entry in WalkDir::new(&abs)
            .max_depth(10)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                e.depth() == 0
                    || !(e.file_type().is_dir()
                        && SKIP_DIRS.iter().any(|d| e.file_name().to_string_lossy().eq_ignore_ascii_case(d)))
            })
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            if out.len() >= MAX_WALK_FILES {
                capped = true;
                break;
            }
            let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            push(entry.into_path(), bytes, &mut out);
        }
    }

    out.sort_by(|a, b| {
        priority(&a.rel)
            .cmp(&priority(&b.rel))
            .then(a.rel.matches('/').count().cmp(&b.rel.matches('/').count()))
            .then(a.rel.to_ascii_lowercase().cmp(&b.rel.to_ascii_lowercase()))
    });
    (out, problems, capped)
}

/// Sizes only (nothing is read), for the chip in the chat panel.
pub fn context_pack_info(root: Option<&str>, paths: &[String]) -> Result<ContextPackInfo, String> {
    let (files, problems, capped) = collect(root, paths);
    if files.is_empty() {
        if let Some(p) = problems.into_iter().next() {
            return Err(p);
        }
    }
    let text: Vec<&Candidate> = files.iter().filter(|c| c.text_like).collect();
    Ok(ContextPackInfo {
        files: files.len(),
        text_files: text.len(),
        text_bytes: text.iter().map(|c| c.bytes).sum(),
        capped,
    })
}

fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Build the text for one attachment in at most `budget_chars` characters.
///
/// Files are taken in priority order and only ever whole (a cut file would make Scout's
/// exact-text edits fail). The listing always comes first, so Scout knows what exists even
/// when little fits.
pub fn build_context_pack(root: Option<&str>, paths: &[String], budget_chars: usize) -> ContextPack {
    let (files, problems, capped) = collect(root, paths);

    // Read the text files that could fit, in priority order.
    let mut bodies: Vec<Option<String>> = vec![None; files.len()];
    let listing_estimate: usize = files.iter().take(MAX_LISTED_FILES).map(|c| c.rel.len() + 14).sum::<usize>() + 160;
    let mut remaining = budget_chars.saturating_sub(listing_estimate);
    for (i, c) in files.iter().enumerate() {
        if !c.text_like || c.bytes as usize + c.rel.len() + 12 > remaining {
            continue;
        }
        let Ok(raw) = fs::read(&c.abs) else { continue };
        let Ok(text) = String::from_utf8(raw) else { continue };
        let cost = text.len() + c.rel.len() + 12;
        if cost <= remaining {
            remaining -= cost;
            bodies[i] = Some(text);
        }
    }
    let inlined = bodies.iter().filter(|b| b.is_some()).count();

    let mut text = String::new();
    if files.is_empty() {
        text.push_str("No files found.\n");
    } else {
        text.push_str(&format!(
            "{} {} ({} in full below, marked *). Paths are relative to the open folder; use read_file for the others.\n",
            files.len(),
            if files.len() == 1 { "file" } else { "files" },
            inlined
        ));
        for (i, c) in files.iter().enumerate().take(MAX_LISTED_FILES) {
            let mark = if bodies[i].is_some() { "* " } else { "  " };
            text.push_str(&format!("{mark}{} ({})\n", c.rel, human_size(c.bytes)));
        }
        if files.len() > MAX_LISTED_FILES {
            text.push_str(&format!("  …and {} more files\n", files.len() - MAX_LISTED_FILES));
        }
        if capped {
            text.push_str("  (the folder is very large, so only part of it was looked at)\n");
        }
    }
    for p in &problems {
        text.push_str(&format!("Could not attach {p}\n"));
    }
    for (i, c) in files.iter().enumerate() {
        if let Some(body) = &bodies[i] {
            text.push_str(&format!("\n=== {} ===\n", c.rel));
            text.push_str(body);
            if !body.ends_with('\n') {
                text.push('\n');
            }
        }
    }

    ContextPack { text, files_total: files.len(), files_inlined: inlined }
}

/// True when `file` is one of `paths` or inside one of them (both as the panel sends them).
pub fn covered_by(file: &str, paths: &[String]) -> bool {
    let norm = |s: &str| s.trim().replace('\\', "/").trim_end_matches('/').to_ascii_lowercase();
    let f = norm(file);
    paths.iter().map(|p| norm(p)).any(|p| !p.is_empty() && (f == p || f.starts_with(&format!("{p}/"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_ws(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scout_ctxpack_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let res = dir.join("ws").join("resources").join("bcc-stables");
        for sub in ["client", "server", "shared", "html/img", "locales", "node_modules/x", "stream"] {
            fs::create_dir_all(res.join(sub)).unwrap();
        }
        fs::write(res.join("fxmanifest.lua"), "fx_version 'cerulean'\ngame 'rdr3'\n").unwrap();
        fs::write(res.join("config.lua"), "Config = {}\n").unwrap();
        fs::write(res.join("client").join("main.lua"), "print('client')\n").unwrap();
        fs::write(res.join("server").join("main.lua"), "print('server')\n").unwrap();
        fs::write(res.join("shared").join("utils.lua"), "Utils = {}\n").unwrap();
        fs::write(res.join("locales").join("en.lua"), "Locales = {}\n").unwrap();
        fs::write(res.join("html").join("img").join("logo.png"), [0x89u8, 0x50, 0x4E, 0x47, 0, 0, 0]).unwrap();
        fs::write(res.join("node_modules").join("x").join("index.js"), "module.exports = 1").unwrap();
        fs::write(res.join("stream").join("horse.ytd"), [1u8, 2, 3]).unwrap();
        fs::write(dir.join("outside.lua"), "print('outside')").unwrap();
        dir
    }

    #[test]
    fn a_whole_resource_comes_in_priority_order_without_junk() {
        let dir = temp_ws("order");
        let root = dir.join("ws").to_string_lossy().to_string();
        let pack = build_context_pack(Some(&root), &["resources/bcc-stables".into()], 50_000);
        let t = &pack.text;
        // node_modules and stream are skipped; the image is listed but not inlined.
        assert!(!t.contains("node_modules"), "{t}");
        assert!(!t.contains("horse.ytd"), "{t}");
        assert!(t.contains("  resources/bcc-stables/html/img/logo.png"), "{t}");
        assert!(!t.contains("=== resources/bcc-stables/html/img/logo.png"), "{t}");
        // Manifest first, then config, shared, other Lua; translations last.
        let pos = |s: &str| t.find(&format!("=== resources/bcc-stables/{s} ===")).unwrap_or(usize::MAX);
        assert!(pos("fxmanifest.lua") < pos("config.lua"));
        assert!(pos("config.lua") < pos("shared/utils.lua"));
        assert!(pos("shared/utils.lua") < pos("client/main.lua"));
        assert!(pos("client/main.lua") < pos("locales/en.lua"));
        assert_eq!(pack.files_total, 7);
        assert_eq!(pack.files_inlined, 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_budget_is_kept_and_files_are_never_cut() {
        let dir = temp_ws("budget");
        let root = dir.join("ws").to_string_lossy().to_string();
        let res = dir.join("ws").join("resources").join("bcc-stables");
        fs::write(res.join("client").join("big.lua"), "-- x\n".repeat(4000)).unwrap();
        let pack = build_context_pack(Some(&root), &["resources/bcc-stables".into()], 2_000);
        assert!(pack.text.len() <= 2_000 + 400, "{} chars", pack.text.len());
        assert!(pack.text.contains("  resources/bcc-stables/client/big.lua"), "listed, not inlined");
        assert!(!pack.text.contains("=== resources/bcc-stables/client/big.lua"));
        assert!(pack.text.contains("=== resources/bcc-stables/fxmanifest.lua"), "small, important files still fit");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_outside_the_open_folder_are_refused() {
        let dir = temp_ws("outside");
        let root = dir.join("ws").to_string_lossy().to_string();
        let pack = build_context_pack(Some(&root), &["../outside.lua".into()], 10_000);
        assert!(!pack.text.contains("print('outside')"), "{}", pack.text);
        assert!(pack.text.contains("Could not attach"), "{}", pack.text);
        assert!(context_pack_info(Some(&root), &["../outside.lua".into()]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn overlapping_attachments_are_sent_once() {
        let dir = temp_ws("dedupe");
        let root = dir.join("ws").to_string_lossy().to_string();
        let paths = vec![
            "resources/bcc-stables/client/main.lua".to_string(),
            "resources/bcc-stables/client".to_string(),
        ];
        let pack = build_context_pack(Some(&root), &paths, 50_000);
        assert_eq!(pack.text.matches("=== resources/bcc-stables/client/main.lua ===").count(), 1);
        let info = context_pack_info(Some(&root), &paths).unwrap();
        assert_eq!(info.files, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_whole_open_folder_can_be_attached() {
        let dir = temp_ws("root");
        let root = dir.join("ws").to_string_lossy().to_string();
        let pack = build_context_pack(Some(&root), &[".".into()], 50_000);
        assert!(pack.text.contains("=== resources/bcc-stables/fxmanifest.lua ==="), "{}", pack.text);
        assert!(!pack.text.contains("outside.lua"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn covered_by_matches_files_and_folders() {
        let paths = vec!["C:\\srv\\resources\\bcc-stables".to_string()];
        assert!(covered_by("C:/srv/resources/bcc-stables/client/main.lua", &paths));
        assert!(!covered_by("C:/srv/resources/bcc-stables-extra/main.lua", &paths));
    }
}
