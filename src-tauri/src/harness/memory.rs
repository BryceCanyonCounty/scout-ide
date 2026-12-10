use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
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
        drop(conn);

        if let Some(ws) = workspace_root {
            let _ = self.sync_markdown_mirror(Path::new(ws));
        }

        Ok(entry)
    }

    pub fn delete_memory(&self, id: i64, workspace_root: Option<&str>) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute("DELETE FROM memories WHERE id = ?1", params![id])?;
        drop(conn);
        if let Some(ws) = workspace_root {
            let _ = self.sync_markdown_mirror(Path::new(ws));
        }
        Ok(changed > 0)
    }

    pub fn list_memories(&self, workspace_root: Option<&str>, limit: usize) -> Result<Vec<MemoryEntry>> {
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
                    out.push_str(&format!("- [#{}][{}] {}: {}\n", m.id, m.category, m.title, preview));
                }
                out.push('\n');
            }
        }
        out
    }

    /// Mirror workspace semantic memories into human-editable `.scout/memory/MEMORY.md`
    pub fn sync_markdown_mirror(&self, workspace_root: &Path) -> Result<()> {
        let items = self.list_memories(workspace_root.to_str(), 100)?;
        let dir = workspace_root.join(".scout").join("memory");
        fs::create_dir_all(&dir)?;
        let mut md = String::from("# Scout Semantic Memory\n\nAuto-synced by Scout IDE. Edit via Scout Memory drawer or `memory_save` tool.\n\n");
        for m in items {
            md.push_str(&format!(
                "### [{}] {} (id:{})\n{}\n",
                m.category, m.title, m.id, m.content
            ));
            if !m.tags.is_empty() {
                md.push_str(&format!("_Tags: {}_\n", m.tags));
            }
            md.push('\n');
        }
        fs::write(dir.join("MEMORY.md"), md)?;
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

    // ---------- Episodic Memory (Persisted JSONL Sessions) ----------

    fn sessions_dir(workspace_root: Option<&str>) -> PathBuf {
        if let Some(ws) = workspace_root {
            PathBuf::from(ws).join(".scout").join("sessions")
        } else {
            dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("scout-ide")
                .join("sessions")
        }
    }

    pub fn append_episodic_turn(
        workspace_root: Option<&str>,
        session_id: &str,
        turn: &EpisodicTurn,
    ) -> Result<()> {
        let dir = Self::sessions_dir(workspace_root);
        fs::create_dir_all(&dir)?;
        // Chat history is private: keep it out of the user's Git commits and published repos.
        let ignore = dir.join(".gitignore");
        if workspace_root.is_some() && !ignore.exists() {
            let _ = fs::write(&ignore, "# Scout chat history stays on this PC.\n*\n");
        }
        let safe_id: String = session_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let fname = if safe_id.is_empty() {
            "default.jsonl".to_string()
        } else {
            format!("{}.jsonl", safe_id)
        };
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(fname))?;
        writeln!(f, "{}", serde_json::to_string(turn)?)?;
        Ok(())
    }

    pub fn list_sessions(workspace_root: Option<&str>, limit: usize) -> Vec<SessionSummary> {
        let dir = Self::sessions_dir(workspace_root);
        let Ok(rd) = fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for ent in rd.filter_map(|e| e.ok()) {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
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
        workspace_root: Option<&str>,
        query: &str,
        limit: usize,
    ) -> Vec<EpisodicTurn> {
        let q = query.to_ascii_lowercase();
        let dir = Self::sessions_dir(workspace_root);
        let Ok(rd) = fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        for ent in rd.filter_map(|e| e.ok()) {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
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
    fn chat_history_folder_is_kept_out_of_git() {
        let ws = std::env::temp_dir().join(format!("scout_sessions_ignore_{}", std::process::id()));
        let _ = fs::remove_dir_all(&ws);
        fs::create_dir_all(&ws).unwrap();
        let ws_str = ws.to_string_lossy().to_string();
        let turn = EpisodicTurn {
            timestamp: "2026-12-09T00:00:00Z".into(),
            prompt: "hi".into(),
            reply: "hello".into(),
            provider: "slm".into(),
            edited_files: vec![],
            tools_used: vec![],
        };
        MemoryEngine::append_episodic_turn(Some(&ws_str), "s1", &turn).unwrap();
        let ignore = fs::read_to_string(ws.join(".scout").join("sessions").join(".gitignore")).unwrap();
        assert!(ignore.lines().any(|l| l.trim() == "*"));
        let _ = fs::remove_dir_all(&ws);
    }

    #[test]
    fn saves_searches_and_deletes_semantic_memories() {
        let tmp = std::env::temp_dir().join(format!("scout_mem_test_{}.db", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let mem = MemoryEngine::open(tmp.clone()).unwrap();

        let saved = mem
            .save_memory(
                Some("C:/RedM/FeatherServer"),
                "pitfall",
                "Invisible RedM Ped Fix",
                "Always call Citizen.InvokeNative(0x283978A15512B2FE, ped, true) after CreatePed.",
                "ped,rdr3,native",
            )
            .unwrap();
        assert!(saved.id > 0);

        let hits = mem
            .search_memories(Some("C:/RedM/FeatherServer"), "invisible ped", 5)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].content.contains("0x283978A15512B2FE"));

        let idx = mem.build_prompt_memory_index(Some("C:/RedM/FeatherServer"));
        assert!(idx.contains("Invisible RedM Ped Fix"));

        assert!(mem.delete_memory(saved.id, None).unwrap());
        let _ = fs::remove_file(&tmp);
    }
}
