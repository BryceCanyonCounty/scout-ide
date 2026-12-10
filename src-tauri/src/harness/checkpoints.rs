use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One file exactly as it was before a change. Kept as raw bytes so a file that is not
/// UTF-8 text (an older Windows-1252 script, for example) comes back identical on undo.
#[derive(Debug, Clone)]
pub struct FileCheckpoint {
    pub id: String,
    pub path: String,
    pub existed: bool,
    pub original: Vec<u8>,
    pub timestamp: String,
    pub tool: String,
    /// Already put back (by undoing this change or an earlier change to the same file).
    pub undone: bool,
    /// For a new file: the highest folder above it that did not exist yet. Undo removes the
    /// folders the change made, as long as they are still empty.
    pub first_new_dir: Option<PathBuf>,
}

/// The highest missing folder above `path`, if any.
fn first_missing_dir(path: &Path) -> Option<PathBuf> {
    let mut found = None;
    let mut dir = path.parent();
    while let Some(d) = dir {
        if d.as_os_str().is_empty() || d.exists() {
            break;
        }
        found = Some(d.to_path_buf());
        dir = d.parent();
    }
    found
}

/// Removes the empty folders from `path`'s folder up to and including `top`. Stops at the
/// first folder that still holds anything.
fn remove_empty_dirs_up_to(path: &Path, top: &Path) {
    let mut dir = path.parent();
    while let Some(d) = dir {
        if !d.starts_with(top) || fs::remove_dir(d).is_err() {
            break;
        }
        if d == top {
            break;
        }
        dir = d.parent();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointSummary {
    pub id: String,
    pub path: String,
    pub existed: bool,
    pub timestamp: String,
    pub tool: String,
    #[serde(default)]
    pub undone: bool,
}

/// What one undo did: the file it put back and every change that is now undone (the one
/// asked for plus any later changes to the same file, which the restore also removed).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevertOutcome {
    pub path: String,
    pub undone_ids: Vec<String>,
}

/// Paths compared the way the file system does (Windows ignores case and slash direction).
fn same_file(a: &str, b: &str) -> bool {
    let key = |s: &str| {
        let s = s.replace('\\', "/");
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    key(a) == key(b)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointDiff {
    pub id: String,
    pub path: String,
    pub existed: bool,
    pub before_content: String,
    pub after_content: String,
    pub timestamp: String,
    pub tool: String,
}

const MAX_CHECKPOINTS: usize = 800;
const MAX_CHECKPOINT_BYTES: usize = 128 * 1024 * 1024;

pub struct CheckpointStore {
    items: Mutex<Vec<FileCheckpoint>>,
    seq: Mutex<u64>,
}

impl Default for CheckpointStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CheckpointStore {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(Vec::new()),
            seq: Mutex::new(1),
        }
    }

    /// Capture a snapshot right before a file is changed on disk.
    ///
    /// Fails when the file exists but cannot be read: without the original there is nothing
    /// to undo to, so the caller must not go on to change the file.
    pub fn capture(&self, path: &Path, tool: &str) -> Result<CheckpointSummary> {
        let existed = path.is_file();
        let original = if existed {
            fs::read(path).map_err(|e| {
                anyhow!(
                    "Could not read {} to keep an undo copy, so it was left unchanged ({})",
                    path.display(),
                    e
                )
            })?
        } else {
            Vec::new()
        };

        let mut seq = self.seq.lock().unwrap();
        let id = format!("cp_{}", *seq);
        *seq += 1;
        drop(seq);

        let ts = Utc::now().to_rfc3339();
        let cp = FileCheckpoint {
            id: id.clone(),
            path: path.to_string_lossy().to_string(),
            existed,
            original,
            timestamp: ts.clone(),
            tool: tool.to_string(),
            undone: false,
            first_new_dir: if existed { None } else { first_missing_dir(path) },
        };

        let mut guard = self.items.lock().unwrap();
        guard.push(cp);
        // Keep recent undo copies, oldest dropped first, within a count and a memory ceiling.
        // Roomy enough that one Replace All across a big server can be undone in full.
        let mut bytes: usize = guard.iter().map(|c| c.original.len()).sum();
        while guard.len() > 1 && (guard.len() > MAX_CHECKPOINTS || bytes > MAX_CHECKPOINT_BYTES) {
            bytes -= guard[0].original.len();
            guard.remove(0);
        }

        Ok(CheckpointSummary {
            id,
            path: path.to_string_lossy().to_string(),
            existed,
            timestamp: ts,
            tool: tool.to_string(),
            undone: false,
        })
    }

    pub fn list(&self) -> Vec<CheckpointSummary> {
        self.items
            .lock()
            .unwrap()
            .iter()
            .rev()
            .map(|c| CheckpointSummary {
                id: c.id.clone(),
                path: c.path.clone(),
                existed: c.existed,
                timestamp: c.timestamp.clone(),
                tool: c.tool.clone(),
                undone: c.undone,
            })
            .collect()
    }

    /// Return exact pre-edit and current on-disk content for Visual Diff inspection.
    pub fn diff(&self, checkpoint_id: &str) -> Result<CheckpointDiff> {
        let cp = {
            let guard = self.items.lock().unwrap();
            guard
                .iter()
                .find(|c| c.id == checkpoint_id)
                .cloned()
                .ok_or_else(|| anyhow!("Checkpoint {} not found", checkpoint_id))?
        };
        let p = PathBuf::from(&cp.path);
        let after_content = if p.is_file() {
            fs::read(&p)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        Ok(CheckpointDiff {
            id: cp.id,
            path: cp.path,
            existed: cp.existed,
            before_content: String::from_utf8_lossy(&cp.original).into_owned(),
            after_content,
            timestamp: cp.timestamp,
            tool: cp.tool,
        })
    }

    /// Restore a file to its exact state prior to the agent edit (or delete it if the agent created it).
    pub fn revert(&self, checkpoint_id: &str) -> Result<String> {
        self.revert_with_later(checkpoint_id).map(|o| o.path)
    }

    /// Put a file back the way it was just before one change. Later changes to the same file
    /// are gone after that too, so they are marked undone as well: undoing one of them later
    /// must not bring back the change that was just undone.
    pub fn revert_with_later(&self, checkpoint_id: &str) -> Result<RevertOutcome> {
        let mut guard = self.items.lock().unwrap();
        let idx = guard
            .iter()
            .position(|c| c.id == checkpoint_id)
            .ok_or_else(|| anyhow!("Could not undo this change: its undo copy is no longer kept."))?;
        if guard[idx].undone {
            return Err(anyhow!("Could not undo this change: it was already undone."));
        }
        let cp = guard[idx].clone();

        let p = PathBuf::from(&cp.path);
        if cp.existed {
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&p, &cp.original)?;
        } else if p.is_file() {
            fs::remove_file(&p)?;
            if let Some(top) = &cp.first_new_dir {
                remove_empty_dirs_up_to(&p, top);
            }
        }

        let mut undone_ids = Vec::new();
        for c in guard.iter_mut().skip(idx) {
            if same_file(&c.path, &cp.path) && !c.undone {
                c.undone = true;
                undone_ids.push(c.id.clone());
            }
        }
        Ok(RevertOutcome { path: cp.path, undone_ids })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_and_reverts_file_edits() {
        let tmp = std::env::temp_dir().join(format!("scout_cp_{}.lua", std::process::id()));
        fs::write(&tmp, "local original = true\n").unwrap();

        let store = CheckpointStore::new();
        let cp = store.capture(&tmp, "edit_file").unwrap();
        fs::write(&tmp, "local broken = false\n").unwrap();
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "local broken = false\n");

        let diff = store.diff(&cp.id).unwrap();
        assert_eq!(diff.before_content, "local original = true\n");
        assert_eq!(diff.after_content, "local broken = false\n");

        store.revert(&cp.id).unwrap();
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "local original = true\n");
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn a_file_that_is_not_utf8_comes_back_byte_for_byte() {
        let tmp = std::env::temp_dir().join(format!("scout_cp_latin1_{}.lua", std::process::id()));
        // "-- café" in Windows-1252: 0xE9 is not valid UTF-8.
        let original: &[u8] = b"-- caf\xE9\nlocal a = 1\n";
        fs::write(&tmp, original).unwrap();

        let store = CheckpointStore::new();
        let cp = store.capture(&tmp, "write_file").unwrap();
        fs::write(&tmp, "replaced").unwrap();
        store.revert(&cp.id).unwrap();

        assert_eq!(fs::read(&tmp).unwrap(), original);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn a_file_the_change_created_is_removed_on_revert() {
        let tmp = std::env::temp_dir().join(format!("scout_cp_new_{}.lua", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let store = CheckpointStore::new();
        let cp = store.capture(&tmp, "write_file").unwrap();
        assert!(!cp.existed);
        fs::write(&tmp, "new").unwrap();
        store.revert(&cp.id).unwrap();
        assert!(!tmp.exists());
    }

    #[test]
    fn undoing_an_earlier_change_also_undoes_later_ones_to_the_same_file() {
        let tmp = std::env::temp_dir().join(format!("scout_cp_chain_{}.lua", std::process::id()));
        fs::write(&tmp, "v0").unwrap();
        let store = CheckpointStore::new();
        let first = store.capture(&tmp, "edit_file").unwrap();
        fs::write(&tmp, "v1").unwrap();
        let second = store.capture(&tmp, "edit_file").unwrap();
        fs::write(&tmp, "v2").unwrap();

        let out = store.revert_with_later(&first.id).unwrap();
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "v0");
        assert_eq!(out.undone_ids, vec![first.id.clone(), second.id.clone()]);
        // Undoing the second card now must not bring the first edit back.
        assert!(store.revert_with_later(&second.id).is_err());
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "v0");
        assert!(store.list().iter().all(|c| c.undone));
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn undoing_the_newest_first_then_the_older_one_ends_at_the_start() {
        let tmp = std::env::temp_dir().join(format!("scout_cp_order_{}.lua", std::process::id()));
        fs::write(&tmp, "v0").unwrap();
        let store = CheckpointStore::new();
        let first = store.capture(&tmp, "edit_file").unwrap();
        fs::write(&tmp, "v1").unwrap();
        let second = store.capture(&tmp, "edit_file").unwrap();
        fs::write(&tmp, "v2").unwrap();

        assert_eq!(store.revert_with_later(&second.id).unwrap().undone_ids, vec![second.id.clone()]);
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "v1");
        store.revert_with_later(&first.id).unwrap();
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "v0");
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn a_created_then_edited_file_stays_gone_after_undoing_the_create() {
        let tmp = std::env::temp_dir().join(format!("scout_cp_created_{}.lua", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let store = CheckpointStore::new();
        let create = store.capture(&tmp, "write_file").unwrap();
        fs::write(&tmp, "new").unwrap();
        let edit = store.capture(&tmp, "edit_file").unwrap();
        fs::write(&tmp, "new, edited").unwrap();

        store.revert_with_later(&create.id).unwrap();
        assert!(!tmp.exists());
        assert!(store.revert_with_later(&edit.id).is_err(), "the edit was undone with the create");
        assert!(!tmp.exists());
    }

    #[test]
    fn other_files_are_not_touched() {
        let a = std::env::temp_dir().join(format!("scout_cp_a_{}.lua", std::process::id()));
        let b = std::env::temp_dir().join(format!("scout_cp_b_{}.lua", std::process::id()));
        fs::write(&a, "a0").unwrap();
        fs::write(&b, "b0").unwrap();
        let store = CheckpointStore::new();
        let ca = store.capture(&a, "edit_file").unwrap();
        fs::write(&a, "a1").unwrap();
        let cb = store.capture(&b, "edit_file").unwrap();
        fs::write(&b, "b1").unwrap();
        assert_eq!(store.revert_with_later(&ca.id).unwrap().undone_ids, vec![ca.id.clone()]);
        assert_eq!(fs::read_to_string(&b).unwrap(), "b1");
        store.revert_with_later(&cb.id).unwrap();
        assert_eq!(fs::read_to_string(&b).unwrap(), "b0");
        let _ = fs::remove_file(&a);
        let _ = fs::remove_file(&b);
    }

    #[test]
    fn undoing_a_new_file_removes_the_folders_it_made_but_keeps_the_others() {
        let root = std::env::temp_dir().join(format!("scout_cp_dirs_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("resources")).unwrap();
        let store = CheckpointStore::new();

        // New file in two new folders: both go on undo, the folder that was there stays.
        let new_file = root.join("resources").join("bcc").join("stables").join("config.lua");
        let cp = store.capture(&new_file, "write_file").unwrap();
        fs::create_dir_all(new_file.parent().unwrap()).unwrap();
        fs::write(&new_file, "x").unwrap();
        store.revert(&cp.id).unwrap();
        assert!(!root.join("resources").join("bcc").exists());
        assert!(root.join("resources").is_dir());

        // A folder the user filled in the meantime is kept.
        let cp = store.capture(&new_file, "write_file").unwrap();
        fs::create_dir_all(new_file.parent().unwrap()).unwrap();
        fs::write(&new_file, "x").unwrap();
        fs::write(root.join("resources").join("bcc").join("notes.txt"), "mine").unwrap();
        store.revert(&cp.id).unwrap();
        assert!(!new_file.exists() && !new_file.parent().unwrap().exists());
        assert!(root.join("resources").join("bcc").join("notes.txt").is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
