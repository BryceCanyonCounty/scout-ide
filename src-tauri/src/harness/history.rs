//! Encrypted, per-account local history. The SQLite index holds only sequence numbers.
#[cfg(test)]
use super::CheckpointStore;
use super::FileCheckpoint;
use crate::secrets::store::{seal, unseal};
use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::Path;

pub struct History(Connection);
impl History {
    pub fn open(path: &Path) -> Result<(Self, Vec<FileCheckpoint>, u64)> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS versions(id TEXT PRIMARY KEY, data BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS sequence(id INTEGER PRIMARY KEY CHECK(id=1), next INTEGER);
            INSERT OR IGNORE INTO sequence VALUES(1,1);",
        )?;
        let seq = db.query_row("SELECT next FROM sequence", [], |r| r.get::<_, u64>(0))?;
        let mut items = Vec::new();
        {
            let mut stmt = db.prepare("SELECT data FROM versions ORDER BY rowid")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let bytes = row.get::<_, Vec<u8>>(0)?;
                let plain = unseal(&bytes).context("Cannot decrypt undo data")?;
                let n = plain
                    .iter()
                    .position(|&c| c == b'\n')
                    .context("Invalid history record")?;
                let mut cp: FileCheckpoint = serde_json::from_slice(&plain[..n])?;
                cp.original = plain[n + 1..].to_vec();
                items.push(cp);
            }
        }
        Ok((Self(db), items, seq))
    }
    pub fn save(
        &mut self,
        new: &[FileCheckpoint],
        expired: &[FileCheckpoint],
        next: u64,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        for cp in expired {
            tx.execute("DELETE FROM versions WHERE id=?1", [&cp.id])?;
        }
        for cp in new {
            let mut data = serde_json::to_vec(cp)?;
            data.push(b'\n');
            data.extend_from_slice(&cp.original);
            tx.execute(
                "INSERT INTO versions VALUES(?1,?2)",
                rusqlite::params![cp.id, seal(&data)?],
            )?;
        }
        tx.execute("UPDATE sequence SET next=?1", [next])?;
        tx.commit()?;
        Ok(())
    }
    pub fn forget(&mut self, ids: &[String]) -> Result<()> {
        let tx = self.0.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM versions WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[test]
fn encrypted_history_survives_a_restart_and_tracks_undo() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("client.lua");
    let db = dir.path().join("history.db");
    let mut original = String::from("private original text");
    original.push_str("\nsecond line");
    std::fs::write(&file, &original).unwrap();
    let cp = CheckpointStore::open(&db)
        .save(&file, Some(original.clone()), "new", "editor")
        .unwrap();
    assert!(
        !String::from_utf8_lossy(&std::fs::read(&db).unwrap()).contains("private original text")
    );
    let loaded = CheckpointStore::open(&db);
    assert_eq!(loaded.diff(&cp.id).unwrap().before_content, original);
    loaded.revert(&cp.id).unwrap();
    drop(loaded);
    assert!(CheckpointStore::open(&db).list().is_empty());
    assert_eq!(std::fs::read_to_string(file).unwrap(), original);
}
