use super::{MemoryEngine, SessionSummary};
use anyhow::{bail, Result};
use chrono::Utc;
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::State;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum ChatAction {
    List {
        search: String,
    },
    Open {
        id: String,
    },
    Rename {
        id: String,
        title: String,
    },
    Delete {
        id: String,
    },
    Save {
        id: String,
        prompt: String,
        reply: String,
        provider: String,
        mode: String,
        outcome: Option<String>,
        checkpoints: Vec<String>,
    },
}

// Older desktop turns have no destination metadata. Only offer local-model
// turns from those sessions to the local workspace, never to a cloud chat.
const FILTER: &str = "workspace_key=?1 AND (
    json_extract(body,'$.scope')=?2 OR
    (?3 AND json_extract(body,'$.scope') IS NULL AND json_extract(body,'$.provider') IN ('slm','Scout 1.0','Scout 1.0 Lite'))
)";

impl MemoryEngine {
    fn chat(
        &self,
        root: Option<&str>,
        scope: &str,
        local: bool,
        action: ChatAction,
    ) -> Result<Value> {
        let key = Self::workspace_key(root);
        // A custom endpoint can contain credentials. Never store the raw destination.
        let digest = Sha256::digest(scope.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let conn = self.conn.lock().unwrap();
        let enabled: bool = conn.query_row(
            "SELECT coalesce((SELECT enabled FROM chat_preferences WHERE workspace_key=?1),1)",
            [&key],
            |row| row.get(0),
        )?;
        if !enabled {
            return Ok(Value::Null);
        }
        match action {
            ChatAction::List { search } => {
                let mut stmt = conn.prepare(&format!(
                    "WITH filtered AS (SELECT * FROM chat_turns WHERE {FILTER}),
                    groups_by_id AS (
                        SELECT session_id,MAX(recorded_at) stamp,COUNT(*) turns,MIN(seq) first
                        FROM filtered GROUP BY session_id
                        HAVING MAX(instr(lower(coalesce(json_extract(body,'$.title'),'') || char(10) ||
                            json_extract(body,'$.prompt') || char(10) || json_extract(body,'$.reply')),lower(?4))) > 0
                    )
                    SELECT g.session_id,g.stamp,g.turns,coalesce(json_extract(c.body,'$.title'),substr(json_extract(c.body,'$.prompt'),1,90))
                    FROM groups_by_id g JOIN chat_turns c ON c.seq=g.first ORDER BY stamp DESC"))?;
                let rows = stmt
                    .query_map(params![key, digest, local, search.trim()], |r| {
                        Ok(SessionSummary {
                            id: r.get(0)?,
                            updated_at: r.get(1)?,
                            turns: r.get(2)?,
                            preview: r.get(3)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(json!(rows))
            }
            ChatAction::Open { id } => {
                let mut stmt = conn.prepare(&format!(
                    "SELECT body FROM chat_turns WHERE {FILTER} AND session_id=?4 ORDER BY seq"
                ))?;
                let rows =
                    stmt.query_map(params![key, digest, local, id], |r| r.get::<_, String>(0))?;
                let mut turns = Vec::new();
                for row in rows {
                    turns.push(serde_json::from_str::<Value>(&row?)?);
                }
                Ok(Value::Array(turns))
            }
            ChatAction::Rename { id, title } => {
                let title = title.trim();
                if title.is_empty() || title.chars().count() > 90 {
                    bail!("Choose a title of 1 to 90 characters.");
                }
                Ok(json!(conn.execute(&format!("UPDATE chat_turns SET body=json_set(body,'$.title',?5) WHERE {FILTER} AND session_id=?4"),params![key,digest,local,id,title])?))
            }
            ChatAction::Delete { id } => Ok(json!(conn.execute(
                &format!("DELETE FROM chat_turns WHERE {FILTER} AND session_id=?4"),
                params![key, digest, local, id]
            )?)),
            ChatAction::Save {
                id,
                prompt,
                reply,
                provider,
                mode,
                outcome,
                checkpoints,
            } => {
                let now = Utc::now().to_rfc3339();
                let body = json!({"scope":digest,"timestamp":now,"prompt":prompt,"reply":reply,
                    "provider":provider,"mode":mode,"outcome":outcome,"checkpoints":checkpoints,
                    "edited_files":[],"tools_used":[]});
                conn.execute("INSERT INTO chat_turns(workspace_key,session_id,recorded_at,body) VALUES (?1,?2,?3,?4)",
                    params![key,id,now,body.to_string()])?;
                Ok(Value::Bool(true))
            }
        }
    }
}

#[tauri::command(async)]
pub fn manage_chat(
    state: State<'_, crate::AppState>,
    workspace_root: Option<String>,
    scope: String,
    local: bool,
    action: ChatAction,
) -> Result<Value, String> {
    state
        .memory
        .chat(workspace_root.as_deref(), &scope, local, action)
        .map_err(|e| e.to_string())
}

#[test]
fn desktop_chat_survives_restart_and_keeps_older_local_turns_local() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("memory.db");
    let root = Some("sample");
    let db = MemoryEngine::open(file.clone()).unwrap();
    db.append_episodic_turn(
        root,
        "old",
        &super::EpisodicTurn {
            timestamp: Utc::now().to_rfc3339(),
            prompt: "Earlier".into(),
            reply: "Local answer".into(),
            provider: "Scout 1.0".into(),
            edited_files: vec![],
            tools_used: vec![],
        },
    )
    .unwrap();
    let save = serde_json::from_value(json!({
        "action":"save", "id":"new", "mode":"plan", "provider":"slm",
        "prompt":"Does this work?", "reply":"Plan answer", "checkpoints":[]
    }))
    .unwrap();
    db.chat(root, "local", true, save).unwrap();
    drop(db);
    let db = MemoryEngine::open(file).unwrap();
    let list = || ChatAction::List {
        search: String::new(),
    };
    assert_eq!(
        db.chat(root, "local", true, list())
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(db.chat(root, "cloud", false, list()).unwrap(), json!([]));
    assert!(db
        .search_episodic_sessions(root, "Plan answer", 1)
        .is_empty());
    assert_eq!(db.clear_history(root).unwrap(), 2);
    assert_eq!(db.chat(root, "local", true, list()).unwrap(), json!([]));
}

#[test]
fn chat_scopes_search_and_delete() {
    let db = MemoryEngine::open(":memory:".into()).unwrap();
    let root = Some("sample");
    let run = |action| db.chat(root, "local", true, action).unwrap();
    let save = || ChatAction::Save {
        id: "a".into(),
        prompt: "Fix tax".into(),
        reply: "Fixed".into(),
        provider: "slm".into(),
        mode: "auto".into(),
        outcome: Some("Saved".into()),
        checkpoints: vec!["cp_1".into()],
    };
    let open = || ChatAction::Open { id: "a".into() };
    run(save());
    run(save());
    assert_eq!(run(open())[1]["checkpoints"][0], "cp_1");
    assert_eq!(db.chat(root, "cloud", false, open()).unwrap(), json!([]));
    assert_eq!(
        db.chat(Some("other"), "local", true, open()).unwrap(),
        json!([])
    );
    run(ChatAction::Rename {
        id: "a".into(),
        title: "Taxes".into(),
    });
    assert_eq!(
        run(ChatAction::List {
            search: "FIXED".into()
        })[0]["preview"],
        "Taxes"
    );
    db.set_history(root, false).unwrap();
    assert!(run(save()).is_null());
    assert!(run(open()).is_null());
    db.set_history(root, true).unwrap();
    assert_eq!(run(ChatAction::Delete { id: "a".into() }), 2);
    assert_eq!(run(open()), json!([]));
}
