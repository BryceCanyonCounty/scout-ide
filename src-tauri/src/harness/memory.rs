pub mod chats;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Semantic memory item persisted in SQLite FTS5 + mirrored into `.scout/memory/MEMORY.md`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: i64,
    pub workspace_key: String,
    pub category: String, // "fact" | "preference" | "pitfall" | "schema" | "framework"
    pub title: String,
    pub content: String,
    pub tags: String,
    pub updated_at: String,
    pub hit_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub updated_at: String,
    pub turns: usize,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodicTurn {
    pub timestamp: String,
    pub prompt: String,
    pub reply: String,
    pub provider: String,
    pub edited_files: Vec<String>,
    pub tools_used: Vec<String>,
}

pub struct MemoryEngine {
    conn: Mutex<Connection>,
}

impl MemoryEngine {
    pub fn open(db_path: PathBuf) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&db_path)
            .with_context(|| format!("Failed opening Scout memory DB at {:?}", db_path))?;

        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS chat_turns (
                seq INTEGER PRIMARY KEY,
                workspace_key TEXT NOT NULL,
                session_id TEXT NOT NULL,
                recorded_at TEXT NOT NULL,
                body TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS chat_by_resource ON chat_turns(workspace_key, session_id, seq);
            CREATE TABLE IF NOT EXISTS chat_preferences (
                workspace_key TEXT PRIMARY KEY,
                enabled INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS memories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                workspace_key TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT 'fact',
                title TEXT NOT NULL,
                content TEXT NOT NULL,
                tags TEXT NOT NULL DEFAULT '',
                updated_at TEXT NOT NULL,
                hit_count INTEGER NOT NULL DEFAULT 0
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
                title, content, tags, category,
                content='memories',
                content_rowid='id'
            );

            CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN
                INSERT INTO memories_fts(rowid, title, content, tags, category)
                VALUES (new.id, new.title, new.content, new.tags, new.category);
            END;

            CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN
                INSERT INTO memories_fts(memories_fts, rowid, title, content, tags, category)
                VALUES ('delete', old.id, old.title, old.content, old.tags, old.category);
            END;

            CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE ON memories BEGIN
                INSERT INTO memories_fts(memories_fts, rowid, title, content, tags, category)
                VALUES ('delete', old.id, old.title, old.content, old.tags, old.category);
                INSERT INTO memories_fts(rowid, title, content, tags, category)
                VALUES (new.id, new.title, new.content, new.tags, new.category);
            END;
            "#,
        )?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn workspace_key(workspace_root: Option<&str>) -> String {
        workspace_root
            .map(|w| w.trim().to_ascii_lowercase().replace('\\', "/"))
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| "global".into())
    }

    /// Save or update a semantic memory item and mirror to `<workspace>/.scout/memory/MEMORY.md`
    pub fn save_memory(
        &self,
        workspace_root: Option<&str>,
        category: &str,
        title: &str,
        content: &str,
        tags: &str,
    ) -> Result<MemoryEntry> {
        let ws_key = Self::workspace_key(workspace_root);
        let now = Utc::now().to_rfc3339();
        let cat = if category.trim().is_empty() {
            "fact"
        } else {
            category.trim()
        };

        let conn = self.conn.lock().unwrap();
        let previous = workspace_root.and_then(|_| Self::markdown(&conn, &ws_key).ok());
        // Upsert by (workspace_key, lower(title)) to avoid duplicate memory bloat
        let existing_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM memories WHERE workspace_key = ?1 AND lower(title) = lower(?2) LIMIT 1",
                params![ws_key, title.trim()],
                |r| r.get(0),
            )
            .ok();

        let id = if let Some(eid) = existing_id {
            conn.execute(
                "UPDATE memories SET category = ?1, content = ?2, tags = ?3, updated_at = ?4 WHERE id = ?5",
                params![cat, content.trim(), tags.trim(), now, eid],
            )?;
            eid
        } else {
            conn.execute(
                "INSERT INTO memories (workspace_key, category, title, content, tags, updated_at, hit_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
                params![ws_key, cat, title.trim(), content.trim(), tags.trim(), now],
            )?;
            conn.last_insert_rowid()
        };

        let entry = MemoryEntry {
            id,
            workspace_key: ws_key.clone(),
            category: cat.to_string(),
            title: title.trim().to_string(),
            content: content.trim().to_string(),
            tags: tags.trim().to_string(),
            updated_at: now,
            hit_count: 0,
        };
        if let (Some(ws), Some(before)) = (workspace_root, previous) {
            let _ = Self::sync_markdown_mirror(&conn, Path::new(ws), &ws_key, &before);
        }

        Ok(entry)
    }

    pub fn delete_memory(&self, id: i64, workspace_root: Option<&str>) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let key = Self::workspace_key(workspace_root);
        let previous = workspace_root.and_then(|_| Self::markdown(&conn, &key).ok());
        let changed = conn.execute(
            "DELETE FROM memories WHERE id = ?1 AND workspace_key = ?2",
            params![id, key],
        )?;
        if let (Some(ws), Some(before)) = (workspace_root.filter(|_| changed > 0), previous) {
            let _ = Self::sync_markdown_mirror(&conn, Path::new(ws), &key, &before);
        }
        Ok(changed > 0)
    }

    pub fn list_memories(
        &self,
        workspace_root: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MemoryEntry>> {
        let ws_key = Self::workspace_key(workspace_root);
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, workspace_key, category, title, content, tags, updated_at, hit_count
             FROM memories
             WHERE workspace_key = ?1 OR workspace_key = 'global'
             ORDER BY updated_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![ws_key, limit as i64], |r| {
                Ok(MemoryEntry {
                    id: r.get(0)?,
                    workspace_key: r.get(1)?,
                    category: r.get(2)?,
                    title: r.get(3)?,
                    content: r.get(4)?,
                    tags: r.get(5)?,
                    updated_at: r.get(6)?,
                    hit_count: r.get(7)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows)
    }

    /// FTS5 semantic/keyword search across workspace + global memories
    pub fn search_memories(
        &self,
        workspace_root: Option<&str>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MemoryEntry>> {
        let q = query.trim();
        if q.is_empty() {
            return self.list_memories(workspace_root, limit);
        }
        let ws_key = Self::workspace_key(workspace_root);
        let fts_query = q
            .split_whitespace()
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{}\"*", w.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" OR ");

        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT m.id, m.workspace_key, m.category, m.title, m.content, m.tags, m.updated_at, m.hit_count
             FROM memories_fts f
             JOIN memories m ON m.id = f.rowid
             WHERE memories_fts MATCH ?1
               AND (m.workspace_key = ?2 OR m.workspace_key = 'global')
             ORDER BY bm25(memories_fts)
             LIMIT ?3",
        )?;

        let items: Vec<MemoryEntry> = stmt
            .query_map(params![fts_query, ws_key, limit as i64], |r| {
                Ok(MemoryEntry {
                    id: r.get(0)?,
                    workspace_key: r.get(1)?,
                    category: r.get(2)?,
                    title: r.get(3)?,
                    content: r.get(4)?,
                    tags: r.get(5)?,
                    updated_at: r.get(6)?,
                    hit_count: r.get(7)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        for item in &items {
            let _ = conn.execute(
                "UPDATE memories SET hit_count = hit_count + 1 WHERE id = ?1",
                params![item.id],
            );
        }
        Ok(items)
    }

    /// Progressive-disclosure compact header index (max ~3.5 KB) injected into prompt without context rot
    pub fn build_prompt_memory_index(&self, workspace_root: Option<&str>) -> String {
        let mut out = String::new();

        // 1. Project Static Memory: SCOUT.md
        if let Some(ws) = workspace_root {
            if let Some(scout_md) = Self::read_scout_md(Path::new(ws)) {
                let clipped: String = scout_md.chars().take(2400).collect();
                out.push_str("## Project Instructions (SCOUT.md)\n");
                out.push_str(&clipped);
                out.push_str("\n\n");
            }
        }

        // 2. Semantic Memory Index (top 20 recent/relevant facts, title + 1-line summary)
        if let Ok(items) = self.list_memories(workspace_root, 20) {
            if !items.is_empty() {
                out.push_str("## Semantic Memory Index (call `memory_search` for full details)\n");
                for m in items {
                    let preview: String = m.content.replace('\n', " ").chars().take(120).collect();
                    out.push_str(&format!(
                        "- [#{}][{}] {}: {}\n",
                        m.id, m.category, m.title, preview
                    ));
                }
                out.push('\n');
            }
        }
        out
    }

    // Render with the same connection lock as the mutation. A different database
    // or a hand edit can own the Markdown file even when its name looks familiar.
    fn markdown(conn: &Connection, key: &str) -> Result<String> {
        let mut md = String::from("# Scout Semantic Memory\n\nAuto-synced by Scout IDE. Edit via Scout Memory drawer or `memory_save` tool.\n\n");
        let mut stmt = conn.prepare(
            "SELECT category, title, id, content, tags FROM memories
             WHERE workspace_key = ?1 ORDER BY updated_at DESC, id DESC LIMIT 100",
        )?;
        let mut rows = stmt.query([key])?;
        while let Some(row) = rows.next()? {
            let category: String = row.get(0)?;
            let title: String = row.get(1)?;
            let id: i64 = row.get(2)?;
            let content: String = row.get(3)?;
            let tags: String = row.get(4)?;
            md.push_str(&format!("### [{category}] {title} (id:{id})\n{content}\n"));
            if !tags.is_empty() {
                md.push_str(&format!("_Tags: {tags}_\n"));
            }
            md.push('\n');
        }
        Ok(md)
    }

    // SQLite is authoritative. Never create a missing workspace, follow a link
    // out of it, or replace Markdown that differs from the pre-edit snapshot.
    fn sync_markdown_mirror(
        conn: &Connection,
        workspace_root: &Path,
        key: &str,
        previous: &str,
    ) -> Result<()> {
        if !workspace_root.is_absolute() || key == "global" {
            return Ok(());
        }
        let root = workspace_root.canonicalize()?;
        let mut folder = root.clone();
        for name in [".scout", "memory"] {
            let child = folder.join(name);
            if !child.try_exists()? {
                fs::create_dir(&child)?;
            }
            folder = child.canonicalize()?;
            if !folder.starts_with(&root) || !folder.is_dir() {
                return Ok(());
            }
        }
        let path = folder.join("MEMORY.md");
        let next = Self::markdown(conn, key)?;
        if !path.try_exists()? {
            return crate::workspace::create_new_file(&path, &next);
        }
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_file()
            && meta.len() == previous.len() as u64
            && fs::read(&path)? == previous.as_bytes()
        {
            crate::workspace::atomic_write(&path, next.as_bytes())?;
        }
        Ok(())
    }

    // ---------- Static Project Memory (SCOUT.md) ----------

    pub fn read_scout_md(workspace_root: &Path) -> Option<String> {
        for name in ["SCOUT.md", ".scout/SCOUT.md", "AGENTS.md", "CLAUDE.md"] {
            let p = workspace_root.join(name);
            if p.is_file() {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if !txt.trim().is_empty() {
                        return Some(txt);
                    }
                }
            }
        }
        None
    }

    pub fn save_scout_md(workspace_root: &Path, content: &str) -> Result<String> {
        let p = workspace_root.join("SCOUT.md");
        fs::write(&p, content)?;
        Ok(p.to_string_lossy().to_string())
    }

    // Keep automatic history beside the IDE's own memory database, even when
    // the resource is read-only or the user discards a proposed edit.
    pub fn history_enabled(&self, workspace_root: Option<&str>) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(
            "SELECT coalesce((SELECT enabled FROM chat_preferences WHERE workspace_key=?1),1)",
            [Self::workspace_key(workspace_root)],
            |row| row.get(0),
        )?)
    }

    pub fn set_history(&self, workspace_root: Option<&str>, enabled: bool) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO chat_preferences VALUES (?1,?2) ON CONFLICT(workspace_key) DO UPDATE SET enabled=excluded.enabled",
            params![Self::workspace_key(workspace_root),enabled],
        )?;
        Ok(())
    }

    pub fn clear_history(&self, workspace_root: Option<&str>) -> Result<usize> {
        Ok(self.conn.lock().unwrap().execute(
            "DELETE FROM chat_turns WHERE workspace_key=?1",
            [Self::workspace_key(workspace_root)],
        )?)
    }

    pub fn append_episodic_turn(
        &self,
        workspace_root: Option<&str>,
        session_id: &str,
        turn: &EpisodicTurn,
    ) -> Result<()> {
        let key = Self::workspace_key(workspace_root);
        self.conn.lock().unwrap().execute(
            "INSERT INTO chat_turns (workspace_key,session_id,recorded_at,body)
             SELECT ?1,?2,?3,?4 WHERE coalesce((SELECT enabled FROM chat_preferences WHERE workspace_key=?1),1)",
            params![key,session_id,turn.timestamp,serde_json::to_string(turn)?],
        )?;
        Ok(())
    }

    // Older versions wrote JSONL. Read these without migrating or writing
    // anything into a server, and never follow links out of a selected root.
    fn legacy_files(workspace_root: Option<&str>) -> Vec<PathBuf> {
        let Some((base, dir)) = workspace_root
            .map(|s| {
                let base = PathBuf::from(s);
                let dir = base.join(".scout").join("sessions");
                (base, dir)
            })
            .or_else(|| {
                dirs::data_local_dir().map(|d| {
                    let root = d.join("scout-ide");
                    let dir = root.join("sessions");
                    (root, dir)
                })
            })
        else {
            return vec![];
        };
        let (Ok(root), Ok(dir)) = (base.canonicalize(), dir.canonicalize()) else {
            return vec![];
        };
        if !dir.starts_with(root) {
            return vec![];
        }
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("jsonl"))
            .collect()
    }

    fn local_sessions(
        &self,
        workspace_root: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SessionSummary>> {
        let conn = self.conn.lock().unwrap();
        let mut sql = conn.prepare(
            "WITH groups_by_id AS (
                SELECT session_id, MAX(recorded_at) AS stamp, COUNT(*) AS turns, MIN(seq) AS first
                FROM chat_turns WHERE workspace_key=?1 GROUP BY session_id ORDER BY stamp DESC LIMIT ?2
            )
            SELECT g.session_id,g.stamp,g.turns,coalesce(json_extract(c.body,'$.title'),substr(json_extract(c.body,'$.prompt'),1,90))
            FROM groups_by_id g JOIN chat_turns c ON c.seq=g.first")?;
        let rows = sql.query_map(
            params![Self::workspace_key(workspace_root), limit as i64],
            |r| {
                Ok(SessionSummary {
                    id: r.get(0)?,
                    updated_at: r.get(1)?,
                    turns: r.get(2)?,
                    preview: r.get(3)?,
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_sessions(&self, workspace_root: Option<&str>, limit: usize) -> Vec<SessionSummary> {
        if !self.history_enabled(workspace_root).unwrap_or(false) {
            return vec![];
        }
        let mut out = self
            .local_sessions(workspace_root, limit)
            .unwrap_or_default();
        for p in Self::legacy_files(workspace_root) {
            let Ok(raw) = fs::read_to_string(&p) else {
                continue;
            };
            let turns: Vec<EpisodicTurn> = raw
                .lines()
                .filter_map(|l| serde_json::from_str::<EpisodicTurn>(l).ok())
                .collect();
            if turns.is_empty() {
                continue;
            }
            let id = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "session".into());
            let last = turns.last().unwrap();
            let preview: String = turns
                .first()
                .map(|t| t.prompt.chars().take(90).collect())
                .unwrap_or_default();
            if let Some(newer) = out.iter_mut().find(|s| s.id == id) {
                newer.turns += turns.len();
                newer.preview = preview;
                continue;
            }
            out.push(SessionSummary {
                id,
                updated_at: last.timestamp.clone(),
                turns: turns.len(),
                preview,
            });
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        out.truncate(limit);
        out
    }

    pub fn search_episodic_sessions(
        &self,
        workspace_root: Option<&str>,
        query: &str,
        limit: usize,
    ) -> Vec<EpisodicTurn> {
        if limit == 0 || !self.history_enabled(workspace_root).unwrap_or(false) {
            return vec![];
        }
        let q = query.to_ascii_lowercase();
        let mut hits = Vec::new();
        {
            let conn = self.conn.lock().unwrap();
            let Ok(mut sql) = conn.prepare(
                "SELECT body FROM chat_turns WHERE workspace_key=?1 AND coalesce(json_extract(body,'$.mode'),'build') != 'plan' AND
                 (instr(lower(json_extract(body,'$.prompt')),?2)>0 OR instr(lower(json_extract(body,'$.reply')),?2)>0)
                 ORDER BY seq DESC LIMIT ?3") else { return vec![] };
            let Ok(rows) = sql.query_map(
                params![Self::workspace_key(workspace_root), q, limit as i64],
                |row| row.get::<_, String>(0),
            ) else {
                return vec![];
            };
            for body in rows.flatten() {
                if let Ok(turn) = serde_json::from_str::<EpisodicTurn>(&body) {
                    hits.push(turn)
                }
            }
        }
        if hits.len() >= limit {
            return hits;
        }
        for p in Self::legacy_files(workspace_root) {
            if let Ok(raw) = fs::read_to_string(&p) {
                for line in raw.lines() {
                    if let Ok(turn) = serde_json::from_str::<EpisodicTurn>(line) {
                        if turn.prompt.to_ascii_lowercase().contains(&q)
                            || turn.reply.to_ascii_lowercase().contains(&q)
                        {
                            hits.push(turn);
                            if hits.len() >= limit {
                                return hits;
                            }
                        }
                    }
                }
            }
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_history_is_local_scoped_and_optional() {
        let db = MemoryEngine::open(":memory:".into()).unwrap();
        let ws = tempfile::tempdir().unwrap();
        let ws_str = ws.path().to_str().unwrap();
        let root = Some(ws_str);
        let turn = EpisodicTurn {
            timestamp: "2026-12-09T00:00:00Z".into(),
            prompt: "hi".into(),
            reply: "hello".into(),
            provider: "slm".into(),
            edited_files: vec![],
            tools_used: vec![],
        };
        db.append_episodic_turn(root, "s1", &turn).unwrap();
        assert_eq!(fs::read_dir(ws.path()).unwrap().count(), 0);
        assert_eq!(db.list_sessions(root, 10)[0].preview, "hi");
        assert_eq!(db.search_episodic_sessions(root, "HELLO", 1).len(), 1);
        assert!(db
            .search_episodic_sessions(Some("other"), "hello", 1)
            .is_empty());
        db.set_history(root, false).unwrap();
        db.append_episodic_turn(root, "s2", &turn).unwrap();
        assert!(db.list_sessions(root, 10).is_empty());
        assert!(db.search_episodic_sessions(root, "hello", 1).is_empty());
        let legacy = ws.path().join(".scout/sessions");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(
            legacy.join("old.jsonl"),
            serde_json::to_string(&turn).unwrap(),
        )
        .unwrap();
        db.set_history(root, true).unwrap();
        assert_eq!(db.list_sessions(root, 10).len(), 2);
        assert_eq!(db.clear_history(Some("other")).unwrap(), 0);
        assert_eq!(db.clear_history(root).unwrap(), 1);
        assert_eq!(db.list_sessions(root, 10)[0].id, "old");
        assert!(legacy.join("old.jsonl").is_file());
        let note = db.save_memory(root, "fact", "name", "content", "").unwrap();
        assert!(!db.delete_memory(note.id, Some("other")).unwrap());
        assert!(db.delete_memory(note.id, root).unwrap());
    }

    #[test]
    fn markdown_notes_only_replace_the_previous_database_snapshot() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_str();
        let path = temp.path().join(".scout/memory/MEMORY.md");
        let db = MemoryEngine::open(":memory:".into()).unwrap();
        db.save_memory(None, "fact", "private global", "irrelevant", "")
            .unwrap();
        db.save_memory(root, "fact", "counter", "first", "")
            .unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("first"));
        let saved = db
            .save_memory(root, "fact", "counter", "second", "")
            .unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("second"));
        assert!(!text.contains("private global"));
        let other = MemoryEngine::open(":memory:".into()).unwrap();
        other
            .save_memory(root, "fact", "test", "isolated", "")
            .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);

        let edited = text.replace("second", "manual");
        fs::write(&path, &edited).unwrap();
        db.save_memory(root, "fact", "counter", "third", "")
            .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
        assert!(db.delete_memory(saved.id, root).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
        let missing = temp.path().join("not-a-workspace");
        db.save_memory(missing.to_str(), "fact", "test", "missing", "")
            .unwrap();
        assert!(!missing.exists());
    }

    #[test]
    fn saves_searches_and_deletes_semantic_memories() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_str();
        let mem = MemoryEngine::open(":memory:".into()).unwrap();
        let saved = mem
            .save_memory(
                root,
                "pitfall",
                "Invisible RedM Ped Fix",
                "Always call Citizen.InvokeNative(0x283978A15512B2FE, ped, true) after CreatePed.",
                "ped,rdr3,native",
            )
            .unwrap();
        assert!(saved.id > 0);

        let hits = mem.search_memories(root, "invisible ped", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].content.contains("0x283978A15512B2FE"));

        let idx = mem.build_prompt_memory_index(root);
        assert!(idx.contains("Invisible RedM Ped Fix"));

        assert!(!mem.delete_memory(saved.id, None).unwrap());
        assert!(mem.delete_memory(saved.id, root).unwrap());
        assert!(mem.list_memories(root, 10).unwrap().is_empty());
    }
}
