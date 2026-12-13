pub mod data;
pub mod catalog;

pub mod request;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedLookupEntry {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub camel_name: Option<String>,
    pub namespace: Option<String>,
    pub hash_hex: String,
    pub hash_signed: Option<i64>,
    pub hash_unsigned: Option<i64>,
    pub key_hint: Option<String>,
    pub apiset: Option<String>,
    pub build: Option<String>,
    pub image: Option<String>,
    pub description: Option<String>,
    pub params_json: Option<String>,
    pub return_type: Option<String>,
    pub examples_json: Option<String>,
    pub extra_json: Option<String>,
}

impl RedLookupEntry {
    /// One line a model can write a call from: `NAME 0xHASH (name: type, ...) -> type [side]`,
    /// then the start of the description when there is one.
    pub fn one_line(&self, about_chars: usize) -> String {
        let params = self
            .params_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<Vec<Value>>(raw).ok())
            .map(|list| {
                list.iter()
                    .map(|p| {
                        format!(
                            "{}: {}",
                            p.get("name").and_then(|v| v.as_str()).unwrap_or("p"),
                            p.get("type").and_then(|v| v.as_str()).unwrap_or("any")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let mut out = format!("{} {}", self.name, self.hash_hex);
        if self.kind == "native" {
            out.push_str(&format!(" ({}) -> {}", params, self.return_type.as_deref().unwrap_or("void")));
        } else {
            out.push_str(&format!(" [{}]", self.kind));
        }
        if let Some(side) = self.apiset.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(&format!(" [{}]", side));
        }
        if let Some(hint) = self.key_hint.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(&format!(" key: {}", hint));
        }
        let about: String = self
            .description
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(about_chars)
            .collect();
        if !about.is_empty() {
            out.push_str(&format!(" -- {}", about));
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedLookupStats {
    pub total: i64,
    pub objects: i64,
    pub peds: i64,
    pub natives: i64,
    pub controls: i64,
    pub blips: i64,
    pub vehicles: i64,
    pub db_path: String,
    pub source_dir: Option<String>,
    pub origin: Option<String>,
    pub updated: Option<String>,
    pub retained_controls: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolResolution {
    pub token: String,
    pub entry: Option<RedLookupEntry>,
}

pub struct RedLookupEngine {
    conn: Mutex<Connection>,
    db_path: PathBuf,
    refresh_lock: Mutex<()>,
}

impl RedLookupEngine {
    pub fn open(db_path: PathBuf) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&db_path)
            .with_context(|| format!("Failed to open RedLookup SQLite DB at {:?}", db_path))?;

        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -16000;",
        )?;

        Self::init_schema(&conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
            db_path,
            refresh_lock: Mutex::new(()),
        })
    }

    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                name TEXT NOT NULL,
                camel_name TEXT,
                namespace TEXT,
                hash_hex TEXT NOT NULL,
                hash_signed INTEGER,
                hash_unsigned INTEGER,
                key_hint TEXT,
                apiset TEXT,
                build TEXT,
                image TEXT,
                description TEXT,
                params_json TEXT,
                return_type TEXT,
                examples_json TEXT,
                extra_json TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_entries_kind ON entries(kind);
            CREATE INDEX IF NOT EXISTS idx_entries_hash_hex ON entries(hash_hex);
            CREATE INDEX IF NOT EXISTS idx_entries_name_lower ON entries(LOWER(name));
            CREATE INDEX IF NOT EXISTS idx_entries_camel_lower ON entries(LOWER(camel_name));
            CREATE INDEX IF NOT EXISTS idx_entries_hash_signed ON entries(hash_signed);
            CREATE INDEX IF NOT EXISTS idx_entries_hash_unsigned ON entries(hash_unsigned);

            CREATE VIRTUAL TABLE IF NOT EXISTS entries_fts USING fts5(
                name,
                camel_name,
                namespace,
                hash_hex,
                key_hint,
                description,
                content='entries',
                content_rowid='id',
                tokenize='unicode61 tokenchars _'
            );",
        )?;
        Ok(())
    }

    pub fn stats(&self) -> Result<RedLookupStats> {
        let conn = self.conn.lock().unwrap();
        let count_kind = |kind: &str| -> i64 {
            conn.query_row(
                "SELECT COUNT(*) FROM entries WHERE kind = ?1",
                params![kind],
                |r| r.get(0),
            )
            .unwrap_or(0)
        };
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))
            .unwrap_or(0);
        let stored_src: Option<String> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'source_dir'",
                [],
                |r| r.get(0),
            )
            .ok();

        let meta = |key: &str| -> Option<String> {
            conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |row| row.get(0)).ok()
        };
        Ok(RedLookupStats {
            total,
            objects: count_kind("object"),
            peds: count_kind("ped"),
            natives: count_kind("native"),
            controls: count_kind("control"),
            blips: count_kind("blip"),
            vehicles: count_kind("vehicle"),
            db_path: self.db_path.to_string_lossy().to_string(),
            source_dir: stored_src,
            origin: meta("data_origin"),
            updated: meta("api_updated"),
            retained_controls: meta("retained_controls").and_then(|n| n.parse().ok()).unwrap_or(0),
        })
    }

    /// True once the index holds anything at all. Callers that judge code against the
    /// index (the "unknown native" check) must stay quiet while it is empty.
    pub fn has_data(&self) -> bool {
        self.conn
            .lock()
            .unwrap()
            .query_row("SELECT EXISTS(SELECT 1 FROM entries LIMIT 1)", [], |r| r.get::<_, i64>(0))
            .map(|n| n != 0)
            .unwrap_or(false)
    }

    pub fn meta(&self, key: &str) -> Option<String> {
        self.conn
            .lock()
            .unwrap()
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get(0))
            .ok()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES(?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    /// Ingest all 6 RedLookup datasets from a `redlookup/public/data` directory in a single fast transaction.
    pub fn ingest_from_data_dir(&self, data_dir: &Path) -> Result<RedLookupStats> {
        let _guard = self.refresh_lock.try_lock().map_err(|_| anyhow::anyhow!("RedLookup is already updating."))?;
        self.ingest(data_dir, None)
    }

    pub(crate) fn restore_download(&self, dir: &Path) -> Result<Option<RedLookupStats>> {
        let _guard = self.refresh_lock.try_lock().map_err(|_| anyhow::anyhow!("RedLookup is already updating."))?;
        if self.has_data() {
            return Ok(None);
        }
        self.ingest_with_origin(dir, None, "download").map(Some)
    }

    fn ingest(&self, data_dir: &Path, snapshot: Option<&catalog::Snapshot>) -> Result<RedLookupStats> {
        self.ingest_with_origin(data_dir, snapshot, "folder")
    }

    fn ingest_with_origin(&self, data_dir: &Path, snapshot: Option<&catalog::Snapshot>, local_origin: &str) -> Result<RedLookupStats> {
        // The old index is cleared first, so refuse a folder that would leave it empty.
        if !data::is_complete(data_dir) {
            bail!(
                "{} does not hold the RedLookup data files, so the data was left as it is.",
                data_dir.display()
            );
        }
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        // Old BCC snapshots include extra bindings. Keep only missing hashes,
        // never user-supplied folder contents, when switching to the API.
        if snapshot.is_some() {
            tx.execute_batch(
                "CREATE TEMP TABLE saved_controls AS
                 SELECT * FROM entries WHERE kind='control' AND
                 (SELECT value FROM meta WHERE key='data_origin') IN ('bundled','download','api-v1');"
            )?;
        }
        tx.execute("DELETE FROM entries", [])?;
        tx.execute("DELETE FROM entries_fts", [])?;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO entries (
                    kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                    key_hint, apiset, build, image, description, params_json, return_type,
                    examples_json, extra_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            )?;

            // 1. Objects, Peds, Vehicles, Blips (standard asset arrays)
            let asset_sets = [
                ("object", data_dir.join("objects").join("data.json")),
                ("ped", data_dir.join("peds").join("data.json")),
                ("vehicle", data_dir.join("vehicles").join("data.json")),
                ("blip", data_dir.join("blips").join("data.json")),
            ];

            for (kind, path) in &asset_sets {
                if !path.exists() {
                    continue;
                }
                let raw = fs::read_to_string(path)
                    .with_context(|| format!("Failed reading {:?}", path))?;
                let items: Vec<Value> = serde_json::from_str(&raw)?;
                for item in items {
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    if name.is_empty() {
                        continue;
                    }
                    let signed = item.get("hash").and_then(|v| v.as_i64());
                    let unsigned = signed.map(|s| (s as i32 as u32) as i64);
                    let hex = item
                        .get("hex")
                        .and_then(|v| v.as_str())
                        .map(normalize_hex)
                        .or_else(|| unsigned.map(|u| format!("0x{:08X}", u as u32)))
                        .unwrap_or_default();
                    let image = item
                        .get("image")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());

                    stmt.execute(params![
                        kind,
                        name,
                        Option::<String>::None,
                        Option::<String>::None,
                        hex,
                        signed,
                        unsigned,
                        Option::<String>::None,
                        Option::<String>::None,
                        Option::<String>::None,
                        image,
                        Option::<String>::None,
                        Option::<String>::None,
                        Option::<String>::None,
                        Option::<String>::None,
                        Option::<String>::None,
                    ])?;
                }
            }

            // 2. Controls
            let controls_path = data_dir.join("controls").join("data.json");
            if controls_path.exists() {
                let raw = fs::read_to_string(&controls_path)?;
                let items: Vec<Value> = serde_json::from_str(&raw)?;
                for item in items {
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    if name.is_empty() {
                        continue;
                    }
                    let hex = item
                        .get("hash")
                        .and_then(|v| v.as_str())
                        .map(normalize_hex)
                        .unwrap_or_default();
                    let unsigned = parse_hex_u64(&hex).map(|u| u as i64);
                    let signed = unsigned.map(|u| (u as u32 as i32) as i64);
                    let key_hint = item.get("key").and_then(|v| v.as_str()).map(|s| s.to_string());
                    let contexts = item
                        .get("contexts")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        });
                    let build = item.get("gameversion").map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    });
                    let extra = serde_json::to_string(&item).ok();

                    stmt.execute(params![
                        "control",
                        name,
                        Option::<String>::None,
                        Some("CONTROLS"),
                        hex,
                        signed,
                        unsigned,
                        key_hint,
                        Some("client"),
                        build,
                        Option::<String>::None,
                        contexts,
                        Option::<String>::None,
                        Option::<String>::None,
                        Option::<String>::None,
                        extra,
                    ])?;
                }
            }

            // 3. RDR3 Natives (natives.json)
            let rdr3_path = data_dir.join("natives").join("natives.json");
            if rdr3_path.exists() {
                let raw = fs::read_to_string(&rdr3_path)?;
                let root: HashMap<String, HashMap<String, Value>> = serde_json::from_str(&raw)?;
                for (ns, map) in root {
                    for (hash_key, item) in map {
                        let name = item
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&hash_key);
                        let camel = to_pascal_native(name);
                        let hex = normalize_hex(&hash_key);
                        let comment = item
                            .get("comment")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                        let params_json = item.get("params").and_then(|v| serde_json::to_string(v).ok());
                        let return_type = item
                            .get("return_type")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let build = item
                            .get("build")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let extra = serde_json::json!({
                            "source": "rdr3",
                            "gta_hash": item.get("gta_hash"),
                            "gta_jhash": item.get("gta_jhash"),
                        })
                        .to_string();

                        stmt.execute(params![
                            "native",
                            name,
                            camel,
                            ns,
                            hex,
                            Option::<i64>::None,
                            Option::<i64>::None,
                            Option::<String>::None,
                            Some("client"),
                            build,
                            Option::<String>::None,
                            comment,
                            params_json,
                            return_type,
                            Option::<String>::None,
                            Some(extra),
                        ])?;
                    }
                }
            }

            // 4. CFX Natives (cfx.json)
            let cfx_path = data_dir.join("natives").join("cfx.json");
            if cfx_path.exists() {
                let raw = fs::read_to_string(&cfx_path)?;
                let root: HashMap<String, HashMap<String, Value>> = serde_json::from_str(&raw)?;
                for (ns, map) in root {
                    for (hash_key, item) in map {
                        let name = item
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&hash_key);
                        let camel = to_pascal_native(name);
                        let hex = normalize_hex(&hash_key);
                        let desc = item
                            .get("description")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                        let params_json = item.get("params").and_then(|v| serde_json::to_string(v).ok());
                        let return_type = item
                            .get("results")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let apiset = item
                            .get("apiset")
                            .and_then(|v| v.as_str())
                            .unwrap_or("shared");
                        let examples_json = item
                            .get("examples").filter(|v| !v.is_null())
                            .and_then(|v| serde_json::to_string(v).ok());
                        let extra = serde_json::json!({
                            "source": "cfx",
                            "game": item.get("game"),
                            "resultsDescription": item.get("resultsDescription"),
                        })
                        .to_string();

                        stmt.execute(params![
                            "native",
                            name,
                            camel,
                            ns,
                            hex,
                            Option::<i64>::None,
                            Option::<i64>::None,
                            Option::<String>::None,
                            Some(apiset),
                            Some("CFX"),
                            Option::<String>::None,
                            desc,
                            params_json,
                            return_type,
                            examples_json,
                            Some(extra),
                        ])?;
                    }
                }
            }
        }

        let total: i64 = tx.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))?;
        let kinds: i64 = tx.query_row("SELECT COUNT(DISTINCT kind) FROM entries", [], |r| r.get(0))?;
        if total <= 0 || kinds != 6 {
            bail!("The RedLookup snapshot is incomplete. The current data was kept.");
        }
        tx.execute("DELETE FROM meta WHERE key IN ('source_dir','api_updated','retained_controls','data_origin','data_version')", [])?;
        let put = |key: &str, value: &str| tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES(?1, ?2)", params![key, value]);
        if let Some(snapshot) = snapshot {
            if total != snapshot.expected as i64 { bail!("RedLookup count changed. Retry the refresh."); }
            let retained = tx.execute(
                "INSERT INTO entries SELECT old.* FROM saved_controls old
                 WHERE NOT EXISTS(SELECT 1 FROM entries WHERE kind='control' AND hash_hex=old.hash_hex)",
                [],
            )?;
            tx.execute("DROP TABLE saved_controls", [])?;
            put("retained_controls", &retained.to_string())?;
            put("api_updated", &snapshot.updated)?;
            put("data_origin", "api-v1")?;
            put("data_version", &snapshot.version)?;
        } else {
            put("source_dir", &data_dir.to_string_lossy())?;
            put("data_origin", local_origin)?;
            put("data_version", &data::version_of(data_dir).unwrap_or_default())?;
        }
        tx.execute("INSERT INTO entries_fts(entries_fts) VALUES('rebuild')", [])?;
        tx.commit()?;
        drop(conn);
        self.stats()
    }

    pub fn search(
        &self,
        query: &str,
        kind: Option<&str>,
        namespace: Option<&str>,
        limit: usize,
    ) -> Result<Vec<RedLookupEntry>> {
        let conn = self.conn.lock().unwrap();
        let trimmed = query.trim();
        let cap = limit.clamp(1, 200) as i64;

        if trimmed.is_empty() {
            let mut sql = String::from(
                "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                        key_hint, apiset, build, image, description, params_json, return_type,
                        examples_json, extra_json
                 FROM entries WHERE 1=1",
            );
            let mut bind_vals: Vec<String> = Vec::new();
            if let Some(k) = kind.filter(|s| !s.is_empty() && *s != "all") {
                sql.push_str(&format!(" AND kind = ?{}", bind_vals.len() + 1));
                bind_vals.push(k.to_string());
            }
            if let Some(ns) = namespace.filter(|s| !s.is_empty() && *s != "all") {
                sql.push_str(&format!(" AND namespace = ?{}", bind_vals.len() + 1));
                bind_vals.push(ns.to_string());
            }
            sql.push_str(&format!(" ORDER BY id ASC LIMIT {}", cap));

            let mut stmt = conn.prepare(&sql)?;
            let rows = match bind_vals.len() {
                0 => stmt.query_map([], map_entry)?,
                1 => stmt.query_map(params![bind_vals[0]], map_entry)?,
                _ => stmt.query_map(params![bind_vals[0], bind_vals[1]], map_entry)?,
            };
            return Ok(rows.filter_map(|r| r.ok()).collect());
        }

        // Direct reverse hash lookup (hex 0x... or signed/unsigned decimal integer)
        if trimmed.starts_with("0x") || trimmed.starts_with("0X") {
            let norm = normalize_hex(trimmed);
            let padded = parse_hex_u64(&norm).filter(|v| *v <= u32::MAX as u64).map(|n| format!("0x{n:08X}"));
            let mut stmt = conn.prepare(
                "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                        key_hint, apiset, build, image, description, params_json, return_type,
                        examples_json, extra_json
                 FROM entries
                 WHERE (hash_hex IN (?1, ?5) OR hash_hex LIKE ?2)
                   AND (?3 IS NULL OR kind = ?3)
                 ORDER BY CASE WHEN hash_hex = ?1 THEN 0 ELSE 1 END, id ASC
                 LIMIT ?4",
            )?;
            let like = format!("{}%", norm);
            let kind_opt = kind.filter(|s| !s.is_empty() && *s != "all");
            let rows = stmt.query_map(params![norm, like, kind_opt, cap, padded], map_entry)?;
            let found: Vec<RedLookupEntry> = rows.filter_map(|r| r.ok()).collect();
            if !found.is_empty() {
                return Ok(found);
            }
        } else if let Ok(num) = trimmed.parse::<i64>() {
            let mut stmt = conn.prepare(
                "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                        key_hint, apiset, build, image, description, params_json, return_type,
                        examples_json, extra_json
                 FROM entries
                 WHERE (hash_signed = ?1 OR hash_unsigned = ?1)
                   AND (?2 IS NULL OR kind = ?2)
                 LIMIT ?3",
            )?;
            let kind_opt = kind.filter(|s| !s.is_empty() && *s != "all");
            let rows = stmt.query_map(params![num, kind_opt, cap], map_entry)?;
            let found: Vec<RedLookupEntry> = rows.filter_map(|r| r.ok()).collect();
            if !found.is_empty() {
                return Ok(found);
            }
        }

        // FTS5 prefix search (split tokens safely)
        let fts_query = build_fts_query(trimmed);
        let kind_opt = kind.filter(|s| !s.is_empty() && *s != "all");
        let ns_opt = namespace.filter(|s| !s.is_empty() && *s != "all");

        let mut stmt = conn.prepare(
            "SELECT e.id, e.kind, e.name, e.camel_name, e.namespace, e.hash_hex, e.hash_signed,
                    e.hash_unsigned, e.key_hint, e.apiset, e.build, e.image, e.description,
                    e.params_json, e.return_type, e.examples_json, e.extra_json
             FROM entries_fts f
             JOIN entries e ON e.id = f.rowid
             WHERE entries_fts MATCH ?1
               AND (?2 IS NULL OR e.kind = ?2)
               AND (?3 IS NULL OR e.namespace = ?3)
             ORDER BY
               CASE WHEN LOWER(e.name) = LOWER(?4) OR LOWER(e.camel_name) = LOWER(?4) THEN 0
                    WHEN LOWER(e.name) LIKE LOWER(?5) OR LOWER(e.camel_name) LIKE LOWER(?5) THEN 1
                    ELSE 2 END,
               bm25(entries_fts, 10.0, 10.0, 3.0, 8.0, 5.0, 1.0)
             LIMIT ?6",
        )?;
        let prefix = format!("{}%", trimmed);
        let rows = stmt.query_map(
            params![fts_query, kind_opt, ns_opt, trimmed, prefix, cap],
            map_entry,
        )?;
        let results: Vec<RedLookupEntry> = rows.filter_map(|r| r.ok()).collect();

        // Nothing from the index: names are indexed as whole words (`NETWORK_CLEAR_CLOCK_TIME_OVERRIDE`
        // is one word), so "clock override" finds nothing there. Match every typed word anywhere
        // in the name instead, in any order, shortest names first.
        if results.is_empty() {
            let words: Vec<String> = trimmed
                .split(|c: char| c.is_whitespace() || c == '_')
                .map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
                .filter(|w| !w.is_empty())
                .take(6)
                .collect();
            let words = if words.is_empty() { vec![trimmed.to_string()] } else { words };
            let mut sql = String::from(
                "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                        key_hint, apiset, build, image, description, params_json, return_type,
                        examples_json, extra_json
                 FROM entries
                 WHERE (?1 IS NULL OR kind = ?1)
                   AND (?2 IS NULL OR namespace = ?2)",
            );
            let mut binds: Vec<Option<String>> = vec![kind_opt.map(str::to_string), ns_opt.map(str::to_string)];
            for w in &words {
                let n = binds.len() + 1;
                sql.push_str(&format!(
                    " AND (name LIKE ?{n} OR camel_name LIKE ?{n} OR hash_hex LIKE ?{n} OR key_hint LIKE ?{n})"
                ));
                binds.push(Some(format!("%{}%", w)));
            }
            sql.push_str(&format!(" ORDER BY LENGTH(name) ASC, id ASC LIMIT {}", cap));
            let mut fb = conn.prepare(&sql)?;
            let fb_rows = fb.query_map(rusqlite::params_from_iter(binds.iter()), map_entry)?;
            let all_words: Vec<RedLookupEntry> = fb_rows.filter_map(|r| r.ok()).collect();
            if !all_words.is_empty() || words.len() < 2 {
                return Ok(all_words);
            }

            // No name holds every word ("train carriage detach"): rank the names that hold
            // some of them, most words first, so a search in plain language still finds
            // `_DETACH_WAGON_ENTITY_FROM_TRAIN` and `GET_TRAIN_CARRIAGE`.
            // Filler ("from", "with") is part of many names and would outweigh the words that
            // say what the search is for.
            let words: Vec<String> = words
                .into_iter()
                .filter(|w| w.chars().count() >= 3 && !REQUEST_STOP_WORDS.contains(&w.to_ascii_lowercase().as_str()))
                .collect();
            if words.is_empty() {
                return Ok(Vec::new());
            }
            let mut sql = String::from(
                "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                        key_hint, apiset, build, image, description, params_json, return_type,
                        examples_json, extra_json
                 FROM entries
                 WHERE (?1 IS NULL OR kind = ?1)
                   AND (?2 IS NULL OR namespace = ?2)
                   AND (",
            );
            let mut binds: Vec<Option<String>> = vec![kind_opt.map(str::to_string), ns_opt.map(str::to_string)];
            for (i, w) in words.iter().enumerate() {
                let n = binds.len() + 1;
                if i > 0 {
                    sql.push_str(" OR ");
                }
                sql.push_str(&format!("name LIKE ?{n} OR key_hint LIKE ?{n}"));
                binds.push(Some(format!("%{}%", w)));
            }
            sql.push(')');
            let mut any = conn.prepare(&sql)?;
            let candidates: Vec<RedLookupEntry> = any
                .query_map(rusqlite::params_from_iter(binds.iter()), map_entry)?
                .filter_map(|r| r.ok())
                .collect();
            return Ok(rank_by_words(candidates, &words, limit.clamp(1, 200)));
        }

        Ok(results)
    }

    /// The natives a request written in plain words is about, best first. See `request`.
    ///
    /// The models that most need a native's real name and hash are the ones least likely to
    /// search for it well, so the harness looks these up and hands them over with the request.
    pub fn natives_for_request(&self, text: &str, limit: usize) -> Result<Vec<RedLookupEntry>> {
        let terms = request::request_terms(text);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().unwrap();
        let mut ids: Vec<i64> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        {
            let mut stmt = conn.prepare("SELECT id, name FROM entries WHERE kind = 'native' ORDER BY id")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            for (id, name) in rows.filter_map(|r| r.ok()) {
                ids.push(id);
                names.push(name);
            }
        }
        let mut stmt = conn.prepare(
            "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                    key_hint, apiset, build, image, description, params_json, return_type,
                    examples_json, extra_json
             FROM entries WHERE id = ?1",
        )?;
        let mut out = Vec::new();
        for at in request::rank(&names, &terms, limit) {
            if let Ok(entry) = stmt.query_row(params![ids[at]], map_entry) {
                out.push(entry);
            }
        }
        Ok(out)
    }

    pub fn lookup_exact(&self, token: &str) -> Result<Option<RedLookupEntry>> {
        let conn = self.conn.lock().unwrap();
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }

        if trimmed.starts_with("0x") || trimmed.starts_with("0X") {
            let norm = normalize_hex(trimmed);
            let padded = parse_hex_u64(&norm).filter(|v| *v <= u32::MAX as u64).map(|n| format!("0x{n:08X}"));
            let mut stmt = conn.prepare(
                "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                        key_hint, apiset, build, image, description, params_json, return_type,
                        examples_json, extra_json
                 FROM entries
                 WHERE hash_hex IN (?1, ?2)
                 ORDER BY CASE kind WHEN 'native' THEN 0 WHEN 'control' THEN 1 WHEN 'blip' THEN 2 ELSE 3 END
                 LIMIT 1",
            )?;
            let mut rows = stmt.query_map(params![norm, padded], map_entry)?;
            return Ok(rows.next().and_then(|r| r.ok()));
        }

        let mut stmt = conn.prepare(
            "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                    key_hint, apiset, build, image, description, params_json, return_type,
                    examples_json, extra_json
             FROM entries
             WHERE LOWER(name) = LOWER(?1) OR LOWER(camel_name) = LOWER(?1)
             ORDER BY CASE kind WHEN 'native' THEN 0 WHEN 'blip' THEN 1 WHEN 'ped' THEN 2 WHEN 'vehicle' THEN 3 WHEN 'control' THEN 4 ELSE 5 END
             LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![trimmed], map_entry)?;
        Ok(rows.next().and_then(|r| r.ok()))
    }

    /// True when a native has this name, however it is written: `GET_TRAIN_CARRIAGE`,
    /// `GetTrainCarriage`, with or without the leading underscore.
    pub fn native_named(&self, written: &str) -> Result<bool> {
        let plain: String = written.chars().filter(|c| *c != '_').collect::<String>().to_ascii_lowercase();
        if plain.is_empty() {
            return Ok(false);
        }
        let conn = self.conn.lock().unwrap();
        let found: i64 = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM entries WHERE kind = 'native' AND REPLACE(LOWER(name), '_', '') = ?1)",
            params![plain],
            |r| r.get(0),
        )?;
        Ok(found != 0)
    }

    /// The natives with this name, however it is written (see `native_named`). A name can
    /// have two: the game's own native and a Cfx one for the server.
    pub fn natives_named(&self, written: &str) -> Result<Vec<RedLookupEntry>> {
        let plain: String = written.chars().filter(|c| *c != '_').collect::<String>().to_ascii_lowercase();
        if plain.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kind, name, camel_name, namespace, hash_hex, hash_signed, hash_unsigned,
                    key_hint, apiset, build, image, description, params_json, return_type,
                    examples_json, extra_json
             FROM entries WHERE kind = 'native' AND REPLACE(LOWER(name), '_', '') = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map(params![plain], map_entry)?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Names of the natives whose name holds every one of `words` (plain letters and digits).
    pub fn natives_with_words(&self, words: &[String]) -> Result<Vec<String>> {
        let words: Vec<String> = words
            .iter()
            .map(|w| w.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>())
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let mut sql = String::from("SELECT name FROM entries WHERE kind = 'native'");
        for i in 0..words.len() {
            sql.push_str(&format!(" AND name LIKE ?{}", i + 1));
        }
        let binds: Vec<String> = words.iter().map(|w| format!("%{}%", w)).collect();
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(binds.iter()), |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn resolve_batch(&self, tokens: &[String]) -> Result<Vec<SymbolResolution>> {
        let mut out = Vec::with_capacity(tokens.len());
        for tok in tokens {
            let entry = self.lookup_exact(tok)?;
            out.push(SymbolResolution {
                token: tok.clone(),
                entry,
            });
        }
        Ok(out)
    }

    pub fn list_namespaces(&self) -> Result<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT DISTINCT namespace FROM entries WHERE kind = 'native' AND namespace IS NOT NULL ORDER BY namespace ASC",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Generate a LuaLS EmmyLua annotation file (`rdr3_natives.lua`) for all 7,653 RDR3 + CFX natives.
    pub fn generate_luals_stubs(&self, out_path: &Path) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT name, camel_name, namespace, hash_hex, apiset, description, params_json, return_type
             FROM entries WHERE kind = 'native' ORDER BY namespace, name",
        )?;

        let mut buf = String::with_capacity(1024 * 1024);
        buf.push_str("---@meta\n");
        buf.push_str("-- Auto-generated by Scout IDE (RedLookup Local Engine)\n");
        buf.push_str("-- Provides LuaLS IntelliSense for RDR3 & Cfx.re Natives\n\n");

        let mut count = 0usize;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let camel: Option<String> = row.get(1)?;
            let ns: Option<String> = row.get(2)?;
            let hash_hex: String = row.get(3)?;
            let apiset: Option<String> = row.get(4)?;
            let desc: Option<String> = row.get(5)?;
            let params_json: Option<String> = row.get(6)?;
            let return_type: Option<String> = row.get(7)?;

            let fn_name = camel.unwrap_or_else(|| name.clone());
            // Skip unnamed raw-hash natives as Lua global function declarations
            if fn_name.starts_with("_0x") || fn_name.starts_with("0x") {
                continue;
            }

            if let Some(d) = desc {
                for line in d.lines().take(6) {
                    buf.push_str("--- ");
                    buf.push_str(line);
                    buf.push('\n');
                }
            }
            buf.push_str(&format!(
                "--- `[{} · {} · {}]`\n",
                ns.unwrap_or_else(|| "RDR3".into()),
                apiset.unwrap_or_else(|| "client".into()),
                hash_hex
            ));

            let mut param_names = Vec::new();
            if let Some(pj) = params_json {
                if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&pj) {
                    for (idx, p) in arr.iter().enumerate() {
                        let raw_pname = p
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("arg");
                        let pname = sanitize_lua_ident(raw_pname, idx);
                        let ptype = map_c_type_to_lua(
                            p.get("type").and_then(|v| v.as_str()).unwrap_or("any"),
                        );
                        buf.push_str(&format!("---@param {} {}\n", pname, ptype));
                        param_names.push(pname);
                    }
                }
            }

            if let Some(rt) = return_type {
                if rt != "void" && !rt.is_empty() {
                    buf.push_str(&format!("---@return {}\n", map_c_type_to_lua(&rt)));
                }
            }

            buf.push_str(&format!(
                "function {}({}) end\n\n",
                fn_name,
                param_names.join(", ")
            ));
            count += 1;
        }

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(out_path, buf)?;
        Ok(count)
    }
}

fn map_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<RedLookupEntry> {
    Ok(RedLookupEntry {
        id: row.get(0)?,
        kind: row.get(1)?,
        name: row.get(2)?,
        camel_name: row.get(3)?,
        namespace: row.get(4)?,
        hash_hex: row.get(5)?,
        hash_signed: row.get(6)?,
        hash_unsigned: row.get(7)?,
        key_hint: row.get(8)?,
        apiset: row.get(9)?,
        build: row.get(10)?,
        image: row.get(11)?,
        description: row.get(12)?,
        params_json: row.get(13)?,
        return_type: row.get(14)?,
        examples_json: row.get(15)?,
        extra_json: row.get(16)?,
    })
}

pub fn normalize_hex(raw: &str) -> String {
    let stripped = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    format!("0x{}", stripped.to_ascii_uppercase())
}

fn parse_hex_u64(hex: &str) -> Option<u64> {
    let stripped = hex.trim().trim_start_matches("0x").trim_start_matches("0X");
    u64::from_str_radix(stripped, 16).ok()
}

pub fn to_pascal_native(screaming: &str) -> String {
    if screaming.starts_with("_0x") || screaming.starts_with("0x") {
        return screaming.to_string();
    }
    let leading_underscore = screaming.starts_with('_');
    let mut out = String::new();
    if leading_underscore {
        out.push('_');
    }
    for part in screaming.trim_start_matches('_').split('_') {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            for ch in chars {
                out.push(ch.to_ascii_lowercase());
            }
        }
    }
    out
}

fn build_fts_query(input: &str) -> String {
    let tokens: Vec<String> = input
        .split_whitespace()
        .filter_map(|t| {
            let clean: String = t
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if clean.is_empty() {
                None
            } else {
                Some(format!("\"{}\"*", clean))
            }
        })
        .collect();
    if tokens.is_empty() {
        "\"\"".to_string()
    } else {
        tokens.join(" AND ")
    }
}

/// Order entries by how many of `words` their name (or key) holds, then shortest name first.
/// A word that few of the entries hold counts for more than one most of them hold.
/// When three or more entries hold the most words any entry holds, only those come back: the
/// ones that hold fewer would only be noise after them.
fn rank_by_words(entries: Vec<RedLookupEntry>, words: &[String], limit: usize) -> Vec<RedLookupEntry> {
    let holds = |e: &RedLookupEntry, w: &str| {
        let w = w.to_ascii_uppercase();
        e.name.to_ascii_uppercase().contains(&w)
            || e.key_hint.as_deref().is_some_and(|k| k.to_ascii_uppercase().contains(&w))
    };
    let weights: Vec<f64> = words
        .iter()
        .map(|w| {
            let n = entries.iter().filter(|e| holds(e, w)).count().max(1);
            1.0 + 1.0 / n as f64
        })
        .collect();
    let mut ranked: Vec<(usize, f64, RedLookupEntry)> = entries
        .into_iter()
        .map(|e| {
            let held: Vec<f64> = words.iter().zip(&weights).filter(|(w, _)| holds(&e, w)).map(|(_, wt)| *wt).collect();
            (held.len(), held.iter().sum(), e)
        })
        .collect();
    let most = ranked.iter().map(|r| r.0).max().unwrap_or(0);
    if most > 1 && ranked.iter().filter(|r| r.0 == most).count() >= 3 {
        ranked.retain(|r| r.0 == most);
    }
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.2.name.len().cmp(&b.2.name.len()))
            .then(a.2.id.cmp(&b.2.id))
    });
    ranked.into_iter().take(limit).map(|(_, _, e)| e).collect()
}

/// Words that say nothing about which native a request needs.
const REQUEST_STOP_WORDS: &[&str] = &[
    "about", "after", "again", "also", "always", "another", "anything", "appreciated", "around", "because",
    "been", "before", "being", "below", "best", "between", "both", "build", "call", "called", "calls",
    "cannot", "change", "changes", "check", "code", "could", "create", "currently", "days", "different",
    "does", "doing", "done", "dont", "down", "each", "else", "error", "errors", "even", "every", "example",
    "file", "files", "find", "fine", "first", "from", "function", "functions", "game", "given", "give",
    "going", "good", "have", "having", "hello", "help", "here", "hope", "into", "issue", "issues", "just",
    "keep", "know", "knowledge", "like", "line", "lines", "look", "make", "makes", "making", "many",
    "message", "more", "most", "much", "name", "native", "natives", "need", "needs", "never", "only",
    "other", "over", "please", "problem", "question", "read", "really", "redm", "resolve", "resource",
    "right", "same", "scout", "script", "scripts", "should", "show", "some", "something", "sort", "still",
    "stuck", "such", "suggestions", "sure", "take", "tell", "than", "thanks", "that", "their", "them",
    "then", "there", "these", "they", "thing", "things", "this", "those", "through", "time", "tried",
    "trying", "under", "until", "used", "using", "very", "want", "wanted", "what", "when", "where",
    "which", "while", "whole", "will", "with", "without", "work", "working", "works", "would", "write",
    "wrong", "your",
];

fn sanitize_lua_ident(name: &str, idx: usize) -> String {
    let clean: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let reserved = [
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if",
        "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
    ];
    if clean.is_empty() || clean.chars().next().unwrap().is_ascii_digit() {
        format!("p{}", idx)
    } else if reserved.contains(&clean.as_str()) {
        format!("{}_", clean)
    } else {
        clean
    }
}

fn map_c_type_to_lua(c_type: &str) -> &'static str {
    let t = c_type.trim().trim_end_matches('*').trim();
    match t {
        "int" | "float" | "long" | "Hash" | "Entity" | "Ped" | "Vehicle" | "Object" | "Player"
        | "Blip" | "Cam" | "ScrHandle" | "AnimScene" | "Volume" | "Prompt" | "ItemSet"
        | "PopZone" | "PersChar" | "FireId" => "number",
        "BOOL" | "bool" => "boolean",
        "const char" | "char" => "string",
        "Vector3" => "vector3",
        "object" => "table",
        "func" => "function",
        _ => "any",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_screaming_native_to_pascal() {
        assert_eq!(to_pascal_native("CREATE_PED"), "CreatePed");
        assert_eq!(to_pascal_native("_UPDATE_PED_VARIATION"), "_UpdatePedVariation");
        assert_eq!(to_pascal_native("_0x53E4D0C079CA6855"), "_0x53E4D0C079CA6855");
    }

    #[test]
    fn ingests_the_supplied_redlookup_data() {
        let data = super::catalog::fixture_dir();
        check_ingestion(&data);
        if let Some(dir) = std::env::var_os("SCOUT_TEST_REDLOOKUP_DATA") {
            check_ingestion(Path::new(&dir));
        }
    }

    fn check_ingestion(local_data: &Path) {
        let fixture=tempfile::tempdir().unwrap();
        let tmp_db = fixture.path().join("index.db");
        let controls:Vec<Value>=serde_json::from_slice(&fs::read(local_data.join("controls/data.json")).unwrap()).unwrap();
        assert!(!controls.is_empty() && controls.iter().all(|c|c["name"].as_str().is_some_and(|s|!s.is_empty())));
        let engine = RedLookupEngine::open(tmp_db.clone()).expect("open db");
        let stats = engine.ingest_from_data_dir(&local_data).expect("ingest");
        assert!(stats.total > 25000, "expected >25k entries, got {}", stats.total);
        assert!(stats.natives > 7000);
        assert!(stats.objects > 18000);
        assert!(stats.peds > 1900);
        // Alternate snapshots may consolidate duplicate definitions. The complete input must survive.
        assert_eq!(stats.controls,controls.len() as i64);
        assert!(stats.controls > 600);
        assert!(stats.blips > 500);
        assert!(stats.vehicles > 100);

        let horse = engine.search("mustang", Some("ped"), None, 10).unwrap();
        assert!(!horse.is_empty());

        let ctrl = engine.lookup_exact("0x4CC0E2FE").unwrap();
        assert!(ctrl.is_some());
        assert_eq!(ctrl.unwrap().key_hint.as_deref(), Some("B"));

        let native = engine.lookup_exact("0x4EDE34FBADD967A6").unwrap();
        assert!(native.is_some());
        assert_eq!(native.unwrap().name, "WAIT");

        drop(engine);
    }

    #[test]
    fn plain_words_find_a_native_in_any_order() {
        let data = super::catalog::fixture_dir();
        let tmp_db = std::env::temp_dir().join(format!("scout_ide_words_{}.db", std::process::id()));
        let _ = fs::remove_file(&tmp_db);
        let engine = RedLookupEngine::open(tmp_db.clone()).expect("open db");
        engine.ingest_from_data_dir(&data).expect("ingest");

        let names = |q: &str| -> Vec<String> {
            engine.search(q, Some("native"), None, 20).unwrap().into_iter().map(|e| e.name).collect()
        };
        for q in ["clock override", "override clock", "clock time override"] {
            assert!(names(q).iter().any(|n| n.contains("CLOCK_TIME_OVERRIDE")), "{q}: {:?}", names(q));
        }
        // What already worked still works.
        assert!(names("set weather").contains(&"SET_WEATHER_TYPE".to_string()));
        assert_eq!(names("CREATE_PED").first().map(String::as_str), Some("CREATE_PED"));

        // No name holds all three words: the ones that hold two come back, not nothing.
        let loose = names("train carriage detach");
        assert!(loose.contains(&"GET_TRAIN_CARRIAGE".to_string()), "{loose:?}");
        assert!(loose.contains(&"_DETACH_WAGON_ENTITY_FROM_TRAIN".to_string()), "{loose:?}");
        // Filler words do not pull in every `..._FROM_...` native, and what comes back is
        // about trains.
        let phrase = names("detach carriage from train");
        assert!(phrase.contains(&"_DETACH_WAGON_ENTITY_FROM_TRAIN".to_string()), "{phrase:?}");
        assert!(phrase.iter().all(|n| n.contains("TRAIN")), "{phrase:?}");
        // Still nothing for words no name holds.
        assert!(names("zzqx vvkw").is_empty());

        let _ = fs::remove_file(&tmp_db);
    }

    #[test]
    fn a_request_in_plain_language_finds_its_natives() {
        let data = super::catalog::fixture_dir();
        let tmp_db = std::env::temp_dir().join(format!("scout_ide_request_{}.db", std::process::id()));
        let _ = fs::remove_file(&tmp_db);
        let engine = RedLookupEngine::open(tmp_db.clone()).expect("open db");
        engine.ingest_from_data_dir(&data).expect("ingest");
        let found = |request: &str| -> Vec<String> {
            engine.natives_for_request(request, 24).unwrap().into_iter().map(|e| e.name).collect()
        };

        let names = found(
            "My script revolves around trains. I've been stuck trying to re-attach a carriage to a train \
             or force a carriage to move independently, for a custom train configuration. Teleporting \
             the carriage down the railroad works but walking inside is an issue.",
        );
        // What the request keeps naming comes first; a word it says once does not crowd that out.
        assert!(names.iter().take(3).any(|n| n == "GET_TRAIN_CARRIAGE"), "{names:?}");
        assert!(names.iter().take(8).all(|n| n.contains("TRAIN")), "{names:?}");
        assert!(names.contains(&"_DETACH_WAGON_ENTITY_FROM_TRAIN".to_string()), "{names:?}");
        assert!(names.iter().all(|n| !n.contains("CONSTRAINED")), "{names:?}");
        assert!(names.len() <= 24);

        // Requests that never name a native still get the ones scripters use for the job.
        let wanted: [(&str, &[&str]); 9] = [
            ("How do I spawn a horse next to the player that they can ride?", &["CREATE_PED", "SET_PED_ONTO_MOUNT"]),
            ("How do I add a map blip for my shop at some coords and give it a name?", &["BLIP_ADD_FOR_COORDS", "_SET_BLIP_NAME"]),
            ("Show a 'Press G to open' prompt when the player is near a door, and run my function when they press it.", &["_UI_PROMPT_SET_ENABLED", "_UI_PROMPT_SET_CONTROL_ACTION", "IS_CONTROL_JUST_PRESSED"]),
            ("How do I set the weather to rain for everyone on the server?", &["SET_WEATHER_TYPE"]),
            ("How do I make the player's ped invincible while they are in my safe zone?", &["SET_ENTITY_INVINCIBLE", "SET_PLAYER_INVINCIBLE"]),
            ("Print the player's coords and heading when they type /pos.", &["GET_ENTITY_COORDS", "GET_ENTITY_HEADING"]),
            ("Give the player a cattleman revolver with 12 bullets from a server command.", &["GIVE_WEAPON_TO_PED", "REGISTER_COMMAND"]),
            ("How do I freeze the time of day at noon for all players?", &["PAUSE_CLOCK", "SET_CLOCK_TIME"]),
            ("Spawn a wagon with two horses hitched to it in front of the player.", &["_CREATE_DRAFT_VEHICLE"]),
        ];
        for (request, natives) in wanted {
            let names = found(request);
            for native in natives {
                assert!(names.iter().any(|n| n == native), "{request}\n  wants {native} in {names:?}");
            }
        }

        // Nothing to look up in small talk, or in words every other native has.
        assert!(found("thanks, that works now").is_empty());
        assert!(found("what does this file do?").is_empty());
        assert!(found("can you give me an example and show the next one?").is_empty());

        let _ = fs::remove_file(&tmp_db);
    }

    #[test]
    fn every_concept_points_at_words_natives_really_have() {
        let data = super::catalog::fixture_dir();
        let tmp_db = std::env::temp_dir().join(format!("scout_ide_concepts_{}.db", std::process::id()));
        let _ = fs::remove_file(&tmp_db);
        let engine = RedLookupEngine::open(tmp_db.clone()).expect("open db");
        engine.ingest_from_data_dir(&data).expect("ingest");
        for said in [
            "spawn", "despawn", "horse", "npc", "noon", "freeze", "rain", "godmode", "revolver", "bullet", "wagon",
            "carriage", "attach", "position", "facing", "teleport", "marker", "button", "emote", "heal", "revive",
            "camera", "music", "prop", "unlock", "burn", "explode", "clothes", "invisible", "killed", "synced",
            "passenger", "canoe", "smoke", "handcuff",
        ] {
            let term = &request::request_terms(said)[0];
            for (name_word, weight) in term.looks_for.iter().filter(|(_, weight)| *weight < 1.0) {
                let _ = weight;
                let holds = engine.natives_with_words(std::slice::from_ref(name_word)).unwrap();
                assert!(
                    holds.iter().any(|n| n.split('_').any(|w| request::is_word(w, name_word))),
                    "'{said}' points at {name_word}, which no native has"
                );
            }
            assert!(term.looks_for.iter().any(|(_, weight)| *weight < 1.0), "'{said}' should mean something");
        }
        let _ = fs::remove_file(&tmp_db);
    }
}
