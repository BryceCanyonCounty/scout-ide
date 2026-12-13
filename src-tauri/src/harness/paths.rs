//! Keeps Scout's file tools inside the folder the user opened.
//!
//! The model chooses the paths it reads and writes, and what the model does can be steered
//! by text inside the files it reads. So a path from the model is never trusted: it is
//! resolved against the open folder and refused when it lands anywhere else.

use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

/// Turn a path supplied by the model into a real location inside the open folder.
///
/// Relative paths are taken from the folder root. `..`, symlinks and junctions are resolved
/// before the check, so none of them can be used to step outside. Writing into `.git` is
/// refused as well: a hook written there would run the next time the user commits.
///
/// The returned path is spelled the way the rest of the app spells it (the folder root as
/// the user opened it, plus the path inside it), so it matches the paths of open tabs.
pub fn resolve_in_workspace(
    workspace_root: Option<&str>,
    raw: &str,
    access: Access,
) -> Result<PathBuf, String> {
    let root_raw = workspace_root
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            // Said so that a question which needs no file still gets answered: told only to
            // "ask the user to open a folder", a small model drops the question and does that.
            "No folder is open in Scout IDE, so there are no files to work with. \
             If the request needs the user's files, ask them to open their server folder. \
             If it is a question you can answer without a file, answer it now."
                .to_string()
        })?;
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("A file path is required.".into());
    }
    // `name:stream` reaches an NTFS alternate data stream: hidden content that no editor
    // shows. Scout never needs one, so any name with a colon is refused outright.
    let has_stream = Path::new(raw)
        .components()
        .any(|c| matches!(c, Component::Normal(name) if name.to_string_lossy().contains(':')));
    if has_stream {
        return Err(format!(
            "{} has a colon (:) in a file or folder name. Scout does not use names like that.",
            raw
        ));
    }

    let root = Path::new(root_raw);
    let canon_root = root
        .canonicalize()
        .map_err(|_| format!("The open folder {} could not be read.", root_raw))?;

    let asked = Path::new(raw);
    let joined = if asked.is_absolute() {
        asked.to_path_buf()
    } else {
        root.join(asked)
    };
    let candidate = normalize(&joined);

    // Resolve links on the part that exists, then add back the part that does not yet
    // (a new file, possibly in new folders).
    let mut existing = candidate.clone();
    let mut pending: Vec<std::ffi::OsString> = Vec::new();
    while existing.symlink_metadata().is_err() {
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                pending.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => return Err(outside_message(raw)),
        }
    }
    let mut resolved = existing
        .canonicalize()
        .map_err(|_| format!("{} could not be read.", raw))?;
    for name in pending.iter().rev() {
        resolved.push(name);
    }

    let inside = resolved
        .strip_prefix(&canon_root)
        .map_err(|_| outside_message(raw))?;

    if access == Access::Write {
        if inside.as_os_str().is_empty() {
            return Err("That path is the folder itself, not a file.".into());
        }
        // Compare names the way Windows reads them: `.git.`, `.git ` and `.git::$DATA` all
        // open the real `.git` folder.
        let touches_git = inside.components().any(|c| {
            matches!(c, Component::Normal(name) if windows_name(&name.to_string_lossy()).eq_ignore_ascii_case(".git"))
        });
        if touches_git {
            return Err(
                "Scout does not write inside the .git folder. Use the Git & Release screen for Git changes."
                    .into(),
            );
        }
    }

    Ok(if inside.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(inside)
    })
}

/// A file or folder name as Windows resolves it: anything from the first `:` on is a stream
/// name, and trailing dots and spaces are dropped.
pub fn windows_name(name: &str) -> &str {
    let base = name.split(':').next().unwrap_or(name);
    base.trim_end_matches(['.', ' '])
}

/// Why writing `path` needs the user's OK first, or `None` for an ordinary file.
///
/// These files steer what Scout (or another assistant) does in every later chat, or how the
/// whole server runs, so text planted in a script must not be able to change them quietly.
pub fn protected_write_reason(workspace_root: Option<&str>, path: &Path) -> Option<String> {
    let root = workspace_root.map(str::trim).filter(|s| !s.is_empty()).map(Path::new);
    let inside = root.and_then(|r| path.strip_prefix(r).ok()).unwrap_or(path);
    let names: Vec<String> = inside
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(windows_name(&n.to_string_lossy()).to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    let file = names.last()?.clone();
    let label = inside.to_string_lossy().replace('\\', "/");
    if names[..names.len() - 1].iter().any(|n| n == ".scout" || n == ".agents") {
        return Some(format!(
            "Scout wants to change {}. That folder holds skills and notes Scout follows in later chats.",
            label
        ));
    }
    match file.as_str() {
        "scout.md" | "agents.md" | "claude.md" => Some(format!(
            "Scout wants to change {}. That file holds instructions AI assistants follow in every chat.",
            label
        )),
        "server.cfg" => Some(format!(
            "Scout wants to change {}, your server's main settings file.",
            label
        )),
        _ => None,
    }
}

fn outside_message(raw: &str) -> String {
    format!(
        "{} is outside the folder that is open in Scout IDE. Scout only reads and changes files inside that folder.",
        raw
    )
}

/// Resolve `.` and `..` by name, without touching the disk.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scout_paths_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ws").join("client")).unwrap();
        fs::create_dir_all(dir.join("ws").join(".git").join("hooks")).unwrap();
        fs::write(dir.join("ws").join("client").join("main.lua"), "print('hi')").unwrap();
        fs::write(dir.join("secret.txt"), "outside").unwrap();
        dir
    }

    #[test]
    fn relative_paths_resolve_inside_the_open_folder() {
        let dir = temp_workspace("rel");
        let root = dir.join("ws");
        let root_str = root.to_string_lossy().to_string();
        let got = resolve_in_workspace(Some(&root_str), "client/main.lua", Access::Read).unwrap();
        assert_eq!(got, root.join("client").join("main.lua"));
        // A file that does not exist yet, in a folder that does not exist yet.
        let new = resolve_in_workspace(Some(&root_str), "server/new/a.lua", Access::Write).unwrap();
        assert_eq!(new, root.join("server").join("new").join("a.lua"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn absolute_paths_inside_are_accepted_and_keep_the_roots_spelling() {
        let dir = temp_workspace("abs");
        let root = dir.join("ws");
        let root_str = root.to_string_lossy().to_string();
        let abs = root.join("client").join("main.lua").to_string_lossy().to_string();
        let got = resolve_in_workspace(Some(&root_str), &abs, Access::Write).unwrap();
        assert_eq!(got, root.join("client").join("main.lua"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_outside_the_open_folder_are_refused() {
        let dir = temp_workspace("out");
        let root = dir.join("ws");
        let root_str = root.to_string_lossy().to_string();
        let outside_abs = dir.join("secret.txt").to_string_lossy().to_string();
        for bad in [
            "../secret.txt",
            "client/../../secret.txt",
            "newdir/../../secret.txt",
            outside_abs.as_str(),
        ] {
            for access in [Access::Read, Access::Write] {
                let got = resolve_in_workspace(Some(&root_str), bad, access);
                assert!(got.is_err(), "{bad} should be refused, got {got:?}");
            }
        }
        #[cfg(windows)]
        {
            let startup = r"C:\Users\Public\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\x.bat";
            assert!(resolve_in_workspace(Some(&root_str), startup, Access::Write).is_err());
            assert!(resolve_in_workspace(Some(&root_str), r"\\server\share\x.lua", Access::Write).is_err());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dot_dot_that_stays_inside_is_fine() {
        let dir = temp_workspace("dots");
        let root = dir.join("ws");
        let root_str = root.to_string_lossy().to_string();
        let got = resolve_in_workspace(Some(&root_str), "client/../client/./main.lua", Access::Read).unwrap();
        assert_eq!(got, root.join("client").join("main.lua"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn writing_into_dot_git_is_refused_but_reading_is_not() {
        let dir = temp_workspace("git");
        let root = dir.join("ws");
        let root_str = root.to_string_lossy().to_string();
        assert!(resolve_in_workspace(Some(&root_str), ".git/hooks/pre-commit", Access::Write).is_err());
        assert!(resolve_in_workspace(Some(&root_str), ".GIT/hooks/pre-commit", Access::Write).is_err());
        assert!(resolve_in_workspace(Some(&root_str), ".git/hooks/pre-commit", Access::Read).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_spellings_of_dot_git_are_refused_too() {
        let dir = temp_workspace("gitspell");
        let root = dir.join("ws");
        let root_str = root.to_string_lossy().to_string();
        for bad in [
            ".git./hooks/pre-commit",
            ".git /hooks/pre-commit",
            ".git.. ./hooks/pre-commit",
            "client/../.GIT./config",
            "newdir/.git./x",
        ] {
            let got = resolve_in_workspace(Some(&root_str), bad, Access::Write);
            assert!(got.is_err(), "{bad} should be refused, got {got:?}");
        }
        // A name that only starts with .git is an ordinary folder.
        assert!(resolve_in_workspace(Some(&root_str), ".github/workflows/x.yml", Access::Write).is_ok());
        assert!(resolve_in_workspace(Some(&root_str), ".gitignore", Access::Write).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn alternate_data_streams_are_refused_for_reading_and_writing() {
        let dir = temp_workspace("ads");
        let root = dir.join("ws");
        let root_str = root.to_string_lossy().to_string();
        for bad in [".git::$DATA", "client/main.lua:hidden", "client/main.lua::$DATA", ".git:x/hooks/a"] {
            for access in [Access::Read, Access::Write] {
                let got = resolve_in_workspace(Some(&root_str), bad, access);
                assert!(got.is_err(), "{bad} should be refused, got {got:?}");
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_names_drop_trailing_dots_spaces_and_streams() {
        assert_eq!(windows_name(".git."), ".git");
        assert_eq!(windows_name(".git . "), ".git");
        assert_eq!(windows_name(".git::$DATA"), ".git");
        assert_eq!(windows_name("main.lua"), "main.lua");
    }

    #[test]
    fn instruction_files_and_server_cfg_need_approval() {
        let root = "C:/srv";
        let ask = |p: &str| protected_write_reason(Some(root), &Path::new(root).join(p));
        assert!(ask("SCOUT.md").is_some());
        assert!(ask("scout.md.").is_some());
        assert!(ask("resources/bcc-stables/AGENTS.md").is_some());
        assert!(ask("CLAUDE.md").is_some());
        assert!(ask(".scout/skills/x/SKILL.md").is_some());
        assert!(ask(".Scout./memory/MEMORY.md").is_some());
        assert!(ask(".agents/skills/x/SKILL.md").is_some());
        assert!(ask("server.cfg").is_some());
        assert!(ask("resources/bcc-stables/client/main.lua").is_none());
        assert!(ask("resources/notes.md").is_none());
        assert!(ask("resources/server.cfg.bak").is_none());
    }

    #[test]
    fn nothing_works_without_an_open_folder() {
        assert!(resolve_in_workspace(None, "client/main.lua", Access::Read).is_err());
        assert!(resolve_in_workspace(Some("  "), "client/main.lua", Access::Write).is_err());
        assert!(resolve_in_workspace(Some("."), "", Access::Read).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_pointing_outside_is_refused() {
        let dir = temp_workspace("junction");
        let root = dir.join("ws");
        let root_str = root.to_string_lossy().to_string();
        let outside = dir.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("o.lua"), "x").unwrap();
        let link = root.join("link");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if made {
            assert!(resolve_in_workspace(Some(&root_str), "link/o.lua", Access::Read).is_err());
            assert!(resolve_in_workspace(Some(&root_str), "link/new.lua", Access::Write).is_err());
            let _ = fs::remove_dir(&link);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
