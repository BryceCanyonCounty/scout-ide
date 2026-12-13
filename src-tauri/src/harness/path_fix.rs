//! Recovers file paths that a model wrote slightly wrong.
//!
//! Small models often drop folder parts they find odd, most of all RedM category folders in
//! brackets: `resources/[local]/saloon/server/main.lua` comes back as
//! `resources/saloon/server/main.lua`. Without help, reading that path fails and the model may
//! then create a stray copy of the file in a new folder next to the real script. These helpers
//! find the one real file or script folder the model meant.

use std::path::{Component, Path, PathBuf};

/// Folders that are never searched.
const SKIP_DIRS: &[&str] = &["node_modules", ".git", "target", "dist", "cache", "stream", ".scout"];
/// Stop looking after this many entries, so a huge folder never stalls a step.
const MAX_ENTRIES: usize = 40_000;

/// A folder or file name compared without letter case or the brackets of a `[category]`
/// folder, which models often drop: `[local]` and `local` are the same here.
fn key(name: &str) -> String {
    name.trim().trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase()
}

/// The plain name parts of a path the model gave (`.` and empty parts dropped).
fn parts(raw: &str) -> Vec<String> {
    raw.split(['/', '\\'])
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != ".")
        .map(key)
        .collect()
}

/// Walks the folder and calls `visit` with each entry's path relative to `root`, split in parts.
fn walk(root: &Path, mut visit: impl FnMut(&Path, &[String], bool)) {
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(rel) = path.strip_prefix(root) else { continue };
            let rel_parts: Vec<String> = rel
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(key(&s.to_string_lossy())),
                    _ => None,
                })
                .collect();
            if kind.is_dir() {
                if SKIP_DIRS.contains(&name.to_ascii_lowercase().as_str()) {
                    continue;
                }
                visit(&path, &rel_parts, true);
                stack.push(path);
            } else {
                visit(&path, &rel_parts, false);
            }
        }
    }
}

/// The one existing file whose path ends with the same last parts as `raw` (at least a folder
/// and the file name, up to three parts). `None` when there is no match or more than one.
pub fn find_intended_file(root: &Path, raw: &str) -> Option<PathBuf> {
    let want = parts(raw);
    if want.len() < 2 {
        return None;
    }
    match_tail(root, &want[want.len() - want.len().min(3)..])
}

/// Like [`find_intended_file`], for a step on a file that must already exist (read or edit):
/// when the last three parts match nothing, the file's folder and name alone are tried, still
/// only when exactly one file matches. `resources/bcc-stables/config.lua` finds
/// `resources/[bcc]/bcc-stables/config.lua`.
pub fn find_intended_existing_file(root: &Path, raw: &str) -> Option<PathBuf> {
    let want = parts(raw);
    if want.len() < 2 {
        return None;
    }
    if want.len() >= 3 {
        let mut three = 0;
        walk(root, |_, rel, is_dir| {
            if !is_dir && rel.ends_with(&want[want.len() - 3..]) {
                three += 1;
            }
        });
        if three > 0 {
            return find_intended_file(root, raw);
        }
    }
    match_tail(root, &want[want.len() - 2..])
}

/// The one file whose path ends with `tail`, or `None` for no match or several.
fn match_tail(root: &Path, tail: &[String]) -> Option<PathBuf> {
    let mut found: Option<PathBuf> = None;
    let mut count = 0;
    walk(root, |path, rel, is_dir| {
        if !is_dir && rel.ends_with(tail) {
            count += 1;
            found = Some(path.to_path_buf());
        }
    });
    if count == 1 {
        found
    } else {
        None
    }
}

/// For a new file whose folders do not exist yet: when the first missing folder has the name of
/// one script folder (it holds `fxmanifest.lua`) somewhere else, the path the model most likely
/// meant, inside that script. `None` when the path is new for real.
pub fn find_intended_new_path(root: &Path, raw: &str) -> Option<PathBuf> {
    let want: Vec<String> = raw
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != ".")
        .map(str::to_string)
        .collect();
    if want.len() < 2 {
        return None;
    }
    // The first folder in the path that does not exist.
    let mut here = root.to_path_buf();
    let mut missing_at = None;
    for (i, part) in want[..want.len() - 1].iter().enumerate() {
        here.push(part);
        if !here.is_dir() {
            missing_at = Some(i);
            break;
        }
    }
    let i = missing_at?;
    let name = key(&want[i]);
    let mut matches: Vec<PathBuf> = Vec::new();
    walk(root, |path, rel, is_dir| {
        // A script folder, or a [category] folder the model wrote without its brackets.
        let bracketed = path
            .file_name()
            .map(|n| n.to_string_lossy().starts_with('['))
            .unwrap_or(false);
        if is_dir && rel.last() == Some(&name) && (bracketed || path.join("fxmanifest.lua").is_file()) {
            matches.push(path.to_path_buf());
        }
    });
    if matches.len() != 1 {
        return None;
    }
    let mut fixed = matches.remove(0);
    for part in &want[i + 1..] {
        fixed.push(part);
    }
    Some(fixed)
}

/// Offer file names to the built-in model after a failed read. Never read their
/// contents, guess a replacement or follow a new directory link. Suggestions
/// are deliberately incomplete and stay in the requested folder.
pub(super) fn nearby_scripts(root: &str, raw: &str) -> Vec<String> {
    use super::paths::{resolve_in_workspace, Access};
    let Ok(path) = resolve_in_workspace(Some(root), raw, Access::Read) else {
        return vec![];
    };
    if !matches!(path.try_exists(), Ok(false))
        || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lua"))
    {
        return vec![];
    }
    let Some(folder) = path.parent() else { return vec![] };
    let Ok(relative) = folder.strip_prefix(root) else { return vec![] };
    if relative.components().any(|part| {
        let s = part.as_os_str().to_string_lossy().to_ascii_lowercase();
        s.starts_with('.') || SKIP_DIRS.contains(&s.as_str())
    }) {
        return vec![];
    }
    let Ok(entries) = std::fs::read_dir(folder) else { return vec![] };
    let mut files = vec![];
    for entry in entries.take(256).flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_file()) { continue; }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".lua") || lower.starts_with('.') || name.len() > 80
            || !name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
            || ["password", "credential", "token", "secret", "webhook", "apikey", "api_key", "private", "license"]
                .iter().any(|word| lower.contains(word))
        {
            continue;
        }
        files.push(name)
    }
    files.sort_by_key(|name| name.to_ascii_lowercase());
    files.truncate(8);
    files
}

/// `path` shown relative to `root` with `/`, for messages to the model.
pub fn rel_label(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn server() -> PathBuf {
        let root = std::env::temp_dir().join(format!("scout_path_fix_{}_{}", std::process::id(), rand_suffix()));
        let _ = fs::remove_dir_all(&root);
        let saloon = root.join("resources").join("[local]").join("saloon");
        fs::create_dir_all(saloon.join("server")).unwrap();
        fs::write(saloon.join("fxmanifest.lua"), "fx_version 'cerulean'").unwrap();
        fs::write(saloon.join("server").join("main.lua"), "print('hi')").unwrap();
        let other = root.join("resources").join("[local]").join("camp");
        fs::create_dir_all(other.join("server")).unwrap();
        fs::write(other.join("fxmanifest.lua"), "fx_version 'cerulean'").unwrap();
        fs::write(other.join("server").join("main.lua"), "print('camp')").unwrap();
        root
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }

    #[test]
    fn a_dropped_category_folder_is_found_again() {
        let root = server();
        let got = find_intended_file(&root, "resources/saloon/server/main.lua").unwrap();
        assert_eq!(rel_label(&root, &got), "resources/[local]/saloon/server/main.lua");
        // The [category] written without its brackets.
        assert!(find_intended_file(&root, "resources/local/saloon/server/main.lua").is_some());
        // Backslashes and other letter case work too.
        assert!(find_intended_file(&root, "Resources\\Saloon\\server\\main.lua").is_some());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_unclear_path_is_not_guessed() {
        let root = server();
        // Two scripts have server/main.lua: no guess.
        assert_eq!(find_intended_file(&root, "server/main.lua"), None);
        // A bare file name is never enough.
        assert_eq!(find_intended_file(&root, "main.lua"), None);
        assert_eq!(find_intended_file(&root, "resources/nothing/server/main.lua"), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_existing_file_is_found_from_its_script_folder_and_name() {
        let root = server();
        fs::write(root.join("resources").join("[local]").join("saloon").join("config.lua"), "Config = {}").unwrap();
        // The category dropped and "resources" kept: three parts match nothing, two match one.
        assert_eq!(find_intended_file(&root, "resources/saloon/config.lua"), None);
        let got = find_intended_existing_file(&root, "resources/saloon/config.lua").unwrap();
        assert_eq!(rel_label(&root, &got), "resources/[local]/saloon/config.lua");
        // Still no guess when two scripts share the folder and name.
        assert_eq!(find_intended_existing_file(&root, "elsewhere/server/main.lua"), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_new_file_in_a_misplaced_script_folder_points_to_the_real_script() {
        let root = server();
        let got = find_intended_new_path(&root, "resources/saloon/client/new.lua").unwrap();
        assert_eq!(rel_label(&root, &got), "resources/[local]/saloon/client/new.lua");
        // The category written without brackets: the new file goes in the real category folder.
        let got = find_intended_new_path(&root, "resources/local/saloon/config.lua").unwrap();
        assert_eq!(rel_label(&root, &got), "resources/[local]/saloon/config.lua");
        // A new script for real: nothing to point to.
        assert_eq!(find_intended_new_path(&root, "resources/[local]/brand_new/client/main.lua"), None);
        let _ = fs::remove_dir_all(&root);
    }
}
