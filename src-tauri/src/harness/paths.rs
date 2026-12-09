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
            "No folder is open in Scout IDE, so there are no files to work with. \
             Ask the user to open their server folder first."
                .to_string()
        })?;
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("A file path is required.".into());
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
        let touches_git = inside.components().any(|c| {
            matches!(c, Component::Normal(name) if name.to_string_lossy().eq_ignore_ascii_case(".git"))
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
