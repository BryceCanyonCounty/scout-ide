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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointSummary {
    pub id: String,
    pub path: String,
    pub existed: bool,
    pub timestamp: String,
    pub tool: String,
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
        let cp = {
            let guard = self.items.lock().unwrap();
            guard
                .iter()
                .find(|c| c.id == checkpoint_id)
                .cloned()
                .ok_or_else(|| anyhow!("Checkpoint {} not found", checkpoint_id))?
        };

        let p = PathBuf::from(&cp.path);
        if cp.existed {
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&p, &cp.original)?;
            Ok(cp.path)
        } else {
            if p.is_file() {
                fs::remove_file(&p)?;
            }
            Ok(cp.path)
        }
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
}
