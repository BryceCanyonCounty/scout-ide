use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileCheckpoint {
    pub id: String,
    pub path: String,
    pub existed: bool,
    pub original_content: String,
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

pub struct CheckpointStore {
    items: Mutex<Vec<FileCheckpoint>>,
    seq: Mutex<u64>,
}

impl CheckpointStore {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(Vec::new()),
            seq: Mutex::new(1),
        }
    }

    /// Capture a pre-edit snapshot right before an agent mutates a file on disk.
    pub fn capture(&self, path: &PathBuf, tool: &str) -> CheckpointSummary {
        let existed = path.is_file();
        let original_content = if existed {
            fs::read_to_string(path).unwrap_or_default()
        } else {
            String::new()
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
            original_content,
            timestamp: ts.clone(),
            tool: tool.to_string(),
        };

        let mut guard = self.items.lock().unwrap();
        guard.push(cp);
        // Retain the latest 80 checkpoints to keep RAM tight
        if guard.len() > 80 {
            let excess = guard.len() - 80;
            guard.drain(0..excess);
        }

        CheckpointSummary {
            id,
            path: path.to_string_lossy().to_string(),
            existed,
            timestamp: ts,
            tool: tool.to_string(),
        }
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
            fs::read_to_string(&p).unwrap_or_default()
        } else {
            String::new()
        };
        Ok(CheckpointDiff {
            id: cp.id,
            path: cp.path,
            existed: cp.existed,
            before_content: cp.original_content,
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
            fs::write(&p, &cp.original_content)?;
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
        let cp = store.capture(&tmp, "edit_file");
        fs::write(&tmp, "local broken = false\n").unwrap();
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "local broken = false\n");

        let diff = store.diff(&cp.id).unwrap();
        assert_eq!(diff.before_content, "local original = true\n");
        assert_eq!(diff.after_content, "local broken = false\n");

        store.revert(&cp.id).unwrap();
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "local original = true\n");
        let _ = fs::remove_file(&tmp);
    }
}
