use crate::hmr::live::LiveDebug;
use crate::workspace::atomic_write;
use anyhow::{anyhow, bail, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// One file exactly as it was before a change. Kept as raw bytes so a file that is not
/// UTF-8 text (an older Windows-1252 script, for example) comes back identical on undo.
#[cfg(windows)]
#[path = "history.rs"]
mod history;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileCheckpoint {
    pub id: String,
    pub path: String,
    pub existed: bool,
    #[serde(skip)]
    pub original: Vec<u8>,
    pub after: [u8; 32],
    pub batch: u64,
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
        if cfg!(windows) {
            s.to_lowercase()
        } else {
            s
        }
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

const MAX_OPERATIONS: usize = 800;
const MAX_CHECKPOINT_BYTES: usize = 128 * 1024 * 1024;

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct FileEdit {
    pub path: String,
    /// Null means the file must still be absent.
    pub expected: Option<String>,
    pub content: String,
}

#[derive(Serialize)]
pub struct BatchUndo {
    pub restored: Vec<String>,
    pub failed: Vec<(String, String)>,
}

pub fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(anyhow!("Could not read {}: {e}", path.display())),
    }
}

fn matches_disk(edit: &FileEdit) -> Result<()> {
    if edit
        .expected
        .as_ref()
        .is_some_and(|s| crate::hmr::live::has_probe(s.as_bytes()))
        || crate::hmr::live::has_probe(edit.content.as_bytes())
    {
        bail!("The live debugger is reloading this script. Detach before saving.");
    }
    if read_optional(Path::new(&edit.path))? != edit.expected {
        bail!(
            "{} changed on disk. Review the new version before saving.",
            edit.path
        );
    }
    Ok(())
}

fn restore(cp: &FileCheckpoint) -> Result<()> {
    let path = Path::new(&cp.path);
    if cp.existed {
        atomic_write(path, &cp.original)?;
    } else {
        fs::remove_file(path)?;
        if let Some(top) = &cp.first_new_dir {
            remove_empty_dirs_up_to(path, top);
        }
    }
    Ok(())
}

fn unchanged(path: &str, after: [u8; 32]) -> Result<()> {
    if fs::read(path)
        .map(|b| <[u8; 32]>::from(Sha256::digest(b)))
        .ok()
        != Some(after)
    {
        bail!(
            "{} changed since this edit. Review the diff before restoring it.",
            path
        );
    }
    Ok(())
}

pub struct CheckpointStore {
    debugger: Option<Arc<LiveDebug>>,
    items: Mutex<Vec<FileCheckpoint>>,
    seq: Mutex<u64>,
    #[cfg(windows)]
    history: Option<Mutex<history::History>>,
}

impl Default for CheckpointStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CheckpointStore {
    pub fn new() -> Self {
        Self {
            debugger: None,
            items: Mutex::new(Vec::new()),
            seq: Mutex::new(1),
            #[cfg(windows)]
            history: None,
        }
    }

    pub fn open(path: &Path) -> Self {
        #[cfg(windows)]
        match history::History::open(path) {
            Ok((db, items, seq)) => {
                return Self {
                    debugger: None,
                    items: Mutex::new(items),
                    seq: Mutex::new(seq),
                    history: Some(Mutex::new(db)),
                }
            }
            Err(e) => log::warn!("History could not load. Using this session only. {e}"),
        }
        #[cfg(not(windows))]
        let _ = path;
        Self::new()
    }

    pub fn with_debugger(mut self, debugger: Arc<LiveDebug>) -> Self {
        self.debugger = Some(debugger);
        self
    }

    pub fn save(
        &self,
        path: &Path,
        expected: Option<String>,
        content: &str,
        tool: &str,
    ) -> Result<CheckpointSummary> {
        let edit = FileEdit {
            path: path.to_string_lossy().into_owned(),
            expected,
            content: content.into(),
        };
        Ok(self.commit(vec![edit], tool)?.remove(0))
    }

    /// Serialize all writers, validate every base revision, then publish each file by rename.
    /// Undo copies are retained or evicted as a whole operation.
    pub fn commit(&self, edits: Vec<FileEdit>, tool: &str) -> Result<Vec<CheckpointSummary>> {
        if edits.is_empty() {
            return Ok(Vec::new());
        }
        let mut guard = self.items.lock().unwrap();
        let permit = self
            .debugger
            .as_ref()
            .map(|hub| hub.guard_edits(edits.iter().map(|edit| Path::new(&edit.path))))
            .transpose()
            .map_err(anyhow::Error::msg)?;
        let mut seen = std::collections::HashSet::new();
        let mut size = 0;
        for e in &edits {
            if !seen.insert(e.path.replace('\\', "/").to_lowercase()) {
                bail!("Duplicate write to {}", e.path);
            }
            size += e.expected.as_ref().map_or(0, String::len);
            if size > MAX_CHECKPOINT_BYTES {
                bail!("Undo copies exceed 128 MiB. Split this operation into smaller changes.");
            }
            matches_disk(e)?;
        }
        let mut seq = self.seq.lock().unwrap();
        let batch = *seq;
        let mut pending = Vec::new();
        for e in &edits {
            let path = Path::new(&e.path);
            let cp = FileCheckpoint {
                id: format!("cp_{}", *seq),
                path: e.path.clone(),
                batch,
                existed: e.expected.is_some(),
                original: e
                    .expected
                    .as_deref()
                    .unwrap_or_default()
                    .as_bytes()
                    .to_vec(),
                after: Sha256::digest(e.content.as_bytes()).into(),
                timestamp: Utc::now().to_rfc3339(),
                tool: tool.into(),
                undone: false,
                first_new_dir: first_missing_dir(path),
            };
            *seq += 1;
            if let Err(err) = matches_disk(e).and_then(|_| atomic_write(path, e.content.as_bytes()))
            {
                let mut errors = vec![format!("Could not save {}: {err:#}", e.path)];
                if let Some(top) = &cp.first_new_dir {
                    remove_empty_dirs_up_to(path, top);
                }
                while let Some(saved) = pending.pop() {
                    let saved: FileCheckpoint = saved;
                    if let Err(reason) =
                        unchanged(&saved.path, saved.after).and_then(|_| restore(&saved))
                    {
                        errors.push(format!("Rollback failed for {}: {reason:#}", saved.path));
                        guard.push(saved);
                    }
                }
                bail!("{}", errors.join("\n"));
            }
            pending.push(cp);
        }
        let result = pending
            .iter()
            .map(|c| CheckpointSummary {
                id: c.id.clone(),
                path: c.path.clone(),
                existed: c.existed,
                timestamp: c.timestamp.clone(),
                tool: c.tool.clone(),
                undone: false,
            })
            .collect();
        drop(permit);
        guard.extend(pending);
        let mut bytes: usize = guard.iter().map(|c| c.original.len()).sum();
        let mut operations = 1 + guard
            .windows(2)
            .filter(|w| w[0].batch != w[1].batch)
            .count();
        let mut start = 0;
        while operations > MAX_OPERATIONS || bytes > MAX_CHECKPOINT_BYTES {
            let oldest = guard[start].batch;
            while start < guard.len() && guard[start].batch == oldest {
                bytes -= guard[start].original.len();
                start += 1;
            }
            operations -= 1;
        }
        #[cfg(windows)]
        if let Some(db) = &self.history {
            let added = guard.partition_point(|c| c.batch < batch);
            if let Err(e) = db
                .lock()
                .unwrap()
                .save(&guard[added..], &guard[..start], *seq)
            {
                log::warn!("Could not persist undo history. {e}");
            }
        }
        guard.drain(..start);
        Ok(result)
    }

    /// Only a complete, still-current Studio batch can be restored. The guard covers validation,
    /// restoration and history so a concurrent IDE edit cannot split the operation.
    pub fn undo_studio(&self, root:&Path, checkpoint_id:&str)->Result<Vec<String>>{
        let mut guard=self.items.lock().unwrap();
        let batch=guard.iter().find(|c|c.id==checkpoint_id&&c.tool=="studio"&&!c.undone)
            .context("That Studio save is no longer available.")?.batch;
        let records:Vec<_>=guard.iter().filter(|c|c.batch==batch).cloned().collect();
        let root=root.canonicalize()?;
        let _permit=self.debugger.as_ref().map(|hub|hub.guard_edits(records.iter().map(|e|Path::new(&e.path))))
            .transpose().map_err(anyhow::Error::msg)?;
        let mut current=Vec::new();
        let mut size=0usize;
        for cp in &records{
            if cp.undone || cp.tool!="studio" || !Path::new(&cp.path).canonicalize()?.starts_with(&root)
                || guard.iter().any(|c|c.batch>batch&&!c.undone&&same_file(&cp.path,&c.path)){
                bail!("This resource has newer edits or a partial restore. Review History first.");
            }
            let bytes=fs::read(&cp.path)?;
            size+=bytes.len();
            if size>MAX_CHECKPOINT_BYTES {bail!("This save exceeds the 128 MiB recovery limit.")}
            if <[u8;32]>::from(Sha256::digest(&bytes))!=cp.after{bail!("{} changed after saving. Nothing was restored.",cp.path)}
            current.push(bytes);
        }
        for (index,cp) in records.iter().enumerate(){
            if let Err(err)=unchanged(&cp.path,cp.after).and_then(|_|restore(cp)){
                let mut failures=vec![format!("Could not restore {}: {err}",cp.path)];
                for (prev,bytes) in records[..index].iter().zip(&current).rev(){
                    let path=Path::new(&prev.path);
                    let result=(||->Result<()>{
                        if prev.existed {unchanged(&prev.path,Sha256::digest(&prev.original).into())?;}
                        else if path.exists(){bail!("File reappeared during recovery.");}
                        if let Some(dir)=path.parent(){fs::create_dir_all(dir)?;}
                        atomic_write(path,bytes)?;
                        Ok(())
                    })();
                    if let Err(e)=result{failures.push(format!("Recovery required for {}: {e}",prev.path))}
                }
                bail!("{}",failures.join("\n"))
            }
        }
        for cp in guard.iter_mut().filter(|c|c.batch==batch){cp.undone=true;}
        #[cfg(windows)]
        if let Some(db)=&self.history{
            let ids:Vec<_>=records.iter().map(|c|c.id.clone()).collect();
            if let Err(e)=db.lock().unwrap().forget(&ids){log::warn!("Could not update history. {e}");}
        }
        Ok(records.into_iter().map(|c|c.path).collect())
    }

    pub fn revert_batch(&self, ids: &[String]) -> BatchUndo {
        let mut result = BatchUndo {
            restored: vec![],
            failed: vec![],
        };
        for id in ids.iter().rev() {
            match self.revert(id) {
                Ok(path) => result.restored.push(path),
                Err(e) => result.failed.push((id.clone(), format!("{e:#}"))),
            }
        }
        result.failed.reverse();
        result
    }

    #[cfg(test)]
    fn capture(&self, path: &Path, tool: &str, after: &str) -> Result<CheckpointSummary> {
        let original = if path.exists() {
            Some(fs::read(path)?)
        } else {
            None
        };
        let mut seq = self.seq.lock().unwrap();
        let cp = FileCheckpoint {
            id: format!("cp_{}", *seq),
            path: path.to_string_lossy().into_owned(),
            batch: *seq,
            existed: original.is_some(),
            original: original.unwrap_or_default(),
            after: Sha256::digest(after.as_bytes()).into(),
            timestamp: Utc::now().to_rfc3339(),
            tool: tool.into(),
            undone: false,
            first_new_dir: first_missing_dir(path),
        };
        *seq += 1;
        let summary = CheckpointSummary {
            id: cp.id.clone(),
            path: cp.path.clone(),
            existed: cp.existed,
            timestamp: cp.timestamp.clone(),
            tool: cp.tool.clone(),
            undone: false,
        };
        self.items.lock().unwrap().push(cp);
        Ok(summary)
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
            .ok_or_else(|| {
                anyhow!("Could not undo this change: its undo copy is no longer kept.")
            })?;
        if guard[idx].undone {
            return Err(anyhow!(
                "Could not undo this change: it was already undone."
            ));
        }
        let cp = guard[idx].clone();
        let _permit = self
            .debugger
            .as_ref()
            .map(|hub| hub.guard_edits([Path::new(&cp.path)]))
            .transpose()
            .map_err(anyhow::Error::msg)?;

        let mut after = cp.after;
        let agent = |tool: &str| matches!(tool, "edit_file" | "write_file");
        for later in guard
            .iter()
            .skip(idx + 1)
            .filter(|c| !c.undone && same_file(&c.path, &cp.path))
        {
            if !agent(&cp.tool)
                || !agent(&later.tool)
                || !later.existed
                || <[u8; 32]>::from(Sha256::digest(&later.original)) != after
            {
                bail!("{} has newer changes. Undo those changes first.", cp.path);
            }
            after = later.after;
        }
        unchanged(&cp.path, after)?;
        restore(&cp)?;

        let mut undone_ids = Vec::new();
        for c in guard.iter_mut().skip(idx) {
            if same_file(&c.path, &cp.path) && !c.undone {
                c.undone = true;
                undone_ids.push(c.id.clone());
            }
        }
        #[cfg(windows)]
        if let Some(db) = &self.history {
            if let Err(e) = db.lock().unwrap().forget(&undone_ids) {
                log::warn!("Could not update history. {e}");
            }
        }
        Ok(RevertOutcome {
            path: cp.path,
            undone_ids,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_studio_checks_all_files_before_a_single_restore() {
        let dir=tempfile::tempdir().unwrap();
        let a=dir.path().join("existing.lua");
        let b=dir.path().join("new.lua");
        fs::write(&a,"original").unwrap();
        let store=CheckpointStore::new();
        let cps=store.commit(vec![
            FileEdit{path:a.display().to_string(),expected:Some("original".into()),content:"changed".into()},
            FileEdit{path:b.display().to_string(),expected:None,content:"generated".into()}
        ],"studio").unwrap();
        fs::write(&b,"manual").unwrap();
        assert!(store.undo_studio(dir.path(),&cps[0].id).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(),"changed");
        assert_eq!(fs::read_to_string(&b).unwrap(),"manual");
        fs::write(&b,"generated").unwrap();
        assert_eq!(store.undo_studio(dir.path(),&cps[1].id).unwrap().len(),2);
        assert_eq!(fs::read_to_string(&a).unwrap(),"original");
        assert!(!b.exists());
        assert!(store.list().iter().all(|cp|cp.undone));
    }

    #[test]
    fn late_write_failure_rolls_back_preceding_files() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.lua");
        let second = dir.path().join("second.lua");
        fs::write(&first, "before").unwrap();
        fs::write(&second, "original").unwrap();
        let original = fs::metadata(&second).unwrap().permissions();
        let mut locked = original.clone();
        locked.set_readonly(true);
        fs::set_permissions(&second, locked).unwrap();
        let store = CheckpointStore::new();
        let result = store.commit(
            vec![
                FileEdit {
                    path: first.display().to_string(),
                    expected: Some("before".into()),
                    content: "after".into(),
                },
                FileEdit {
                    path: second.display().to_string(),
                    expected: Some("original".into()),
                    content: "changed".into(),
                },
            ],
            "studio",
        );
        fs::set_permissions(&second, original).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(first).unwrap(), "before");
        assert_eq!(fs::read_to_string(second).unwrap(), "original");
        assert!(store.list().is_empty());
    }

    #[test]
    fn captures_and_reverts_file_edits() {
        let tmp = std::env::temp_dir().join(format!("scout_cp_{}.lua", std::process::id()));
        fs::write(&tmp, "local original = true\n").unwrap();

        let store = CheckpointStore::new();
        let cp = store
            .capture(&tmp, "edit_file", "local broken = false\n")
            .unwrap();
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
        let cp = store.capture(&tmp, "write_file", "replaced").unwrap();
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
        let cp = store.capture(&tmp, "write_file", "new").unwrap();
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
        let first = store.capture(&tmp, "edit_file", "v1").unwrap();
        fs::write(&tmp, "v1").unwrap();
        let second = store.capture(&tmp, "edit_file", "v2").unwrap();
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
        let first = store.capture(&tmp, "edit_file", "v1").unwrap();
        fs::write(&tmp, "v1").unwrap();
        let second = store.capture(&tmp, "edit_file", "v2").unwrap();
        fs::write(&tmp, "v2").unwrap();

        assert_eq!(
            store.revert_with_later(&second.id).unwrap().undone_ids,
            vec![second.id.clone()]
        );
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
        let create = store.capture(&tmp, "write_file", "new").unwrap();
        fs::write(&tmp, "new").unwrap();
        let edit = store.capture(&tmp, "edit_file", "new, edited").unwrap();
        fs::write(&tmp, "new, edited").unwrap();

        store.revert_with_later(&create.id).unwrap();
        assert!(!tmp.exists());
        assert!(
            store.revert_with_later(&edit.id).is_err(),
            "the edit was undone with the create"
        );
        assert!(!tmp.exists());
    }

    #[test]
    fn other_files_are_not_touched() {
        let a = std::env::temp_dir().join(format!("scout_cp_a_{}.lua", std::process::id()));
        let b = std::env::temp_dir().join(format!("scout_cp_b_{}.lua", std::process::id()));
        fs::write(&a, "a0").unwrap();
        fs::write(&b, "b0").unwrap();
        let store = CheckpointStore::new();
        let ca = store.capture(&a, "edit_file", "a1").unwrap();
        fs::write(&a, "a1").unwrap();
        let cb = store.capture(&b, "edit_file", "b1").unwrap();
        fs::write(&b, "b1").unwrap();
        assert_eq!(
            store.revert_with_later(&ca.id).unwrap().undone_ids,
            vec![ca.id.clone()]
        );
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
        let new_file = root
            .join("resources")
            .join("bcc")
            .join("stables")
            .join("config.lua");
        let cp = store.capture(&new_file, "write_file", "x").unwrap();
        fs::create_dir_all(new_file.parent().unwrap()).unwrap();
        fs::write(&new_file, "x").unwrap();
        store.revert(&cp.id).unwrap();
        assert!(!root.join("resources").join("bcc").exists());
        assert!(root.join("resources").is_dir());

        // A folder the user filled in the meantime is kept.
        let cp = store.capture(&new_file, "write_file", "x").unwrap();
        fs::create_dir_all(new_file.parent().unwrap()).unwrap();
        fs::write(&new_file, "x").unwrap();
        fs::write(root.join("resources").join("bcc").join("notes.txt"), "mine").unwrap();
        store.revert(&cp.id).unwrap();
        assert!(!new_file.exists() && !new_file.parent().unwrap().exists());
        assert!(root
            .join("resources")
            .join("bcc")
            .join("notes.txt")
            .is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
