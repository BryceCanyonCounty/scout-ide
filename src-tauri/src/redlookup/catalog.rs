//! RedLookup's public v1 API serves one file per dataset. Fetch complete
//! snapshots, never editor text or individual symbol queries. Validate the
//! new snapshot before replacing the SQLite index in a single transaction.
use super::{data, parse_hex_u64, RedLookupEngine, RedLookupStats};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io::Read, path::Path, time::Duration};

const DATASETS: [&str; 6] = [
    "objects", "peds", "vehicles", "blips", "controls", "natives",
];
const INDEX: &str = "/api/v1/index.json";
const CFX: &str = "/data/natives/cfx.json";
const LIMIT: u64 = 16 * 1024 * 1024;

pub(super) struct Snapshot {
    pub version: String,
    pub updated: String,
    pub expected: usize,
    pub dir: tempfile::TempDir,
}

fn fetch(agent: &ureq::Agent, path: &str) -> Result<Value> {
    // Build each path locally. URLs in the catalog are descriptive metadata.
    let resp = agent
        .get(&format!("https://redlookup.com{path}"))
        .set("Accept", "application/json")
        .call()
        .map_err(|_| {
            anyhow::anyhow!("Could not reach RedLookup. Check your connection and retry.")
        })?;
    ensure!(
        resp.status() == 200,
        "RedLookup returned an incomplete response."
    );
    let mut bytes = Vec::new();
    resp.into_reader().take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT, "RedLookup response too large.");
    serde_json::from_slice(&bytes).context("RedLookup returned an invalid response.")
}

fn checked_items<'a>(index: &Value, dataset: &str, value: &'a Value) -> Result<&'a [Value]> {
    ensure!(
        index["version"] == "v1" && value["version"] == "v1" && value["dataset"] == dataset,
        "Unsupported RedLookup format for {dataset}."
    );
    let rows = value["entries"]
        .as_array()
        .context("Missing RedLookup entries.")?;
    let expected = index["datasets"]
        .as_array()
        .context("Missing catalog.")?
        .iter()
        .find(|entry| entry["id"] == dataset)
        .and_then(|entry| entry["count"].as_u64());
    ensure!(
        !rows.is_empty()
            && expected == Some(rows.len() as u64)
            && value["count"].as_u64() == expected,
        "Incomplete {dataset} download. Retry when the catalog is ready."
    );
    for item in rows {
        ensure!(
            item["name"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty() && s.len() <= 512),
            "Missing {dataset} name."
        );
        let native = dataset == "natives";
        let hex = item[if native { "hash" } else { "hex" }]
            .as_str()
            .context("Missing reference hash.")?;
        let number = parse_hex_u64(hex).context("Invalid reference hash.")?;
        if native {
            ensure!(
                item["ns"].as_str().is_some_and(|s| !s.is_empty())
                    && item["params"].is_array()
                    && item["returnType"].is_string()
                    && matches!(item["source"].as_str(), Some("rdr3" | "cfx")),
                "Invalid native signature."
            );
        } else {
            ensure!(
                number <= u32::MAX as u64
                    && item["hash"].as_i64() == Some(number as u32 as i32 as i64),
                "Inconsistent {dataset} hash."
            );
        }
    }
    Ok(rows)
}

fn write_file(path: &Path, value: &Value) -> Result<()> {
    fs::create_dir_all(path.parent().context("Invalid data directory.")?)?;
    fs::write(path, serde_json::to_vec(value)?)?;
    Ok(())
}

// Reuse the local-folder importer, including FTS, without saving a second,
// independently stale copy of the web responses.
fn write_natives(dir: &Path, rows: &[Value], extra: &Value) -> Result<()> {
    let mut cfx = json!({"CFX": {}});
    let mut rdr = json!({});
    let mut by_hash = HashMap::new();
    let definitions = extra["CFX"]
        .as_object()
        .context("Missing Cfx reference details.")?;
    for (key, data) in definitions {
        by_hash.insert(parse_hex_u64(key).context("Bad Cfx hash.")?, data);
    }
    for item in rows {
        let hash = item["hash"].as_str().context("Missing native hash.")?;
        let ns = item["ns"].as_str().context("Missing namespace.")?;
        if item["source"] == "cfx" {
            // The compact v1 response omits examples. Read those from the
            // same publisher and require the hash and name to match.
            let detail = by_hash
                .get(&parse_hex_u64(hash).context("Bad native hash.")?)
                .context("Missing Cfx details. Try refreshing again later.")?;
            ensure!(
                detail["name"] == item["name"],
                "RedLookup versions changed. Try again."
            );
            cfx["CFX"][hash] = json!({
                "name":item["name"],"description":item["comment"],"params":item["params"],
                "apiset":item["apiset"],"results":item["returnType"],"game":detail["game"],
                "examples":detail.get("examples"),"resultsDescription":detail["resultsDescription"]
            });
        } else {
            rdr[ns][hash] = json!({
                "name":item["name"],"comment":item["comment"],"params":item["params"],
                "build":item["build"],"return_type":item["returnType"]
            });
        }
    }
    write_file(&dir.join("natives/natives.json"), &rdr)?;
    write_file(&dir.join("natives/cfx.json"), &cfx)
}

fn build(dir: tempfile::TempDir, mut get: impl FnMut(&str) -> Result<Value>) -> Result<Snapshot> {
    let catalog = get(INDEX)?;
    let updated = catalog["dataUpdated"]
        .as_str()
        .context("Missing update date.")?
        .to_owned();
    chrono::DateTime::parse_from_rfc3339(&updated).context("Invalid RedLookup update date.")?;
    ensure!(
        catalog["sources"]
            .as_object()
            .is_some_and(|m| !m.is_empty()),
        "Missing credits."
    );
    let mut digest = Sha256::new();
    digest.update(serde_json::to_vec(&catalog)?);
    let mut expected = 0;
    for dataset in DATASETS {
        let payload = get(&format!("/api/v1/{dataset}.json"))?;
        let rows = checked_items(&catalog, dataset, &payload)?;
        digest.update(serde_json::to_vec(rows)?);
        expected += rows.len();
        if dataset == "natives" {
            let detail = get(CFX)?;
            digest.update(serde_json::to_vec(&detail)?);
            write_natives(dir.path(), rows, &detail)?;
        } else {
            let mut out = rows.to_vec();
            if dataset == "controls" {
                for row in &mut out {
                    row["hash"] = row["hex"].clone();
                }
            }
            write_file(
                &dir.path().join(dataset).join("data.json"),
                &Value::Array(out),
            )?;
        }
    }
    // A deploy in the middle of the fetch must not mix two snapshots.
    ensure!(
        catalog == get(INDEX)?,
        "RedLookup changed during download. Press retry."
    );
    write_file(&dir.path().join(data::SOURCES_FILE), &catalog["sources"])?;
    let version = digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(Snapshot {
        version,
        updated,
        expected,
        dir,
    })
}

fn download(dir: tempfile::TempDir) -> Result<Snapshot> {
    let agent = ureq::AgentBuilder::new()
        .https_only(true)
        .redirects(0)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .timeout(Duration::from_secs(50))
        .user_agent("scout-ide")
        .build();
    build(dir, |path| fetch(&agent, path))
}

#[cfg(any(test, feature = "verifier"))]
pub(crate) fn fixture_dir() -> std::path::PathBuf {
    // Rust build caches can restore only part of a snapshot under target/.
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../.work/reference-v1")
}

/// Keep the integration tests independent of the app profile and installer.
/// Validate the complete snapshot in memory before publishing a test fixture.
#[cfg(feature = "verifier")]
pub fn prepare_fixture() -> Result<()> {
    let dir = fixture_dir();
    let parent = dir.parent().context("No test cache directory.")?;
    fs::create_dir_all(parent)?;
    if !dir.exists() {
        let snapshot = download(tempfile::tempdir_in(parent)?)?;
        let index = RedLookupEngine::open(":memory:".into())?;
        index.ingest(snapshot.dir.path(), Some(&snapshot))?;
        fs::rename(snapshot.dir.path(), &dir)?;
        println!(
            "Prepared test reference from RedLookup v1 ({})",
            snapshot.updated
        );
    }
    ensure!(data::is_complete(&dir) && data::version_of(&dir).is_some(),
        "Test cache incomplete. Move .work/reference-v1 aside and run npm run reference:prepare.");
    Ok(())
}

pub fn refresh(engine: &RedLookupEngine) -> Result<RedLookupStats> {
    let _guard = engine
        .refresh_lock
        .try_lock()
        .map_err(|_| anyhow::anyhow!("RedLookup is already updating."))?;
    let snapshot = download(tempfile::tempdir()?)?;
    if engine.meta("data_origin").as_deref() == Some("api-v1") {
        if engine.meta("data_version").as_deref() == Some(snapshot.version.as_str())
            && engine.has_data()
        {
            return engine.stats();
        }
        if engine
            .meta("api_updated")
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
            .is_some_and(|last| {
                chrono::DateTime::parse_from_rfc3339(&snapshot.updated).is_ok_and(|new| last > new)
            })
        {
            bail!("RedLookup returned an older catalog. Your current data was kept.");
        }
    }
    engine.ingest(snapshot.dir.path(), Some(&snapshot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_datasets_stale_versions_counts_and_malformed_hashes() {
        let index = json!({"version":"v1","datasets":[{"id":"controls","count":1}]});
        let mut payload = json!({"version":"v1","dataset":"controls","count":1,
            "entries":[{"name":"TRIAL","hash":-1,"hex":"0xFFFFFFFF"}]});
        assert!(checked_items(&index, "controls", &payload).is_ok());
        assert!(checked_items(&index, "blips", &payload).is_err());
        payload["count"] = json!(2);
        assert!(checked_items(&index, "controls", &payload).is_err());
        payload["count"] = json!(1);
        payload["entries"][0]["hash"] = json!(1);
        assert!(checked_items(&index, "controls", &payload).is_err());
        payload["version"] = json!("v2");
        assert!(checked_items(&index, "controls", &payload).is_err());
    }

    #[test]
    fn failed_import_rolls_back_the_index_and_its_version() -> Result<()> {
        let root = tempfile::tempdir()?;
        let engine = RedLookupEngine::open(root.path().join("lookup.db"))?;
        let dir = tempfile::tempdir()?;
        for dataset in DATASETS.into_iter().filter(|d| *d != "natives") {
            let item = if dataset == "controls" {
                json!({"name":"TRIAL","hash":"0xFFFFFFFF"})
            } else {
                json!({"name":"EXAMPLE","hash":1})
            };
            write_file(&dir.path().join(dataset).join("data.json"), &json!([item]))?;
        }
        write_file(
            &dir.path().join("natives/natives.json"),
            &json!({"TRIAL":{"0xFF":{"name":"TRY"}}}),
        )?;
        write_file(
            &dir.path().join("natives/cfx.json"),
            &json!({"CFX":{"0xAA":{"name":"DEMO"}}}),
        )?;
        let mut snap = Snapshot {
            dir,
            version: "one".into(),
            updated: "2026-01-01T00:00:00Z".into(),
            expected: 7,
        };
        engine.ingest(snap.dir.path(), Some(&snap))?;
        snap.expected += 1;
        snap.version = "two".into();
        assert!(engine.ingest(snap.dir.path(), Some(&snap)).is_err());
        drop(engine);
        let reopened = RedLookupEngine::open(root.path().join("lookup.db"))?;
        assert_eq!(reopened.meta("data_version").as_deref(), Some("one"));
        assert_eq!(reopened.stats()?.total, 7);
        assert!(reopened.lookup_exact("TRIAL")?.is_some());
        Ok(())
    }

    #[test]
    fn preserves_missing_legacy_bindings_but_never_mixes_in_a_custom_folder() -> Result<()> {
        let engine = RedLookupEngine::open(":memory:".into())?;
        let dir = tempfile::tempdir()?;
        for dataset in ["objects", "peds", "vehicles", "blips"] {
            write_file(
                &dir.path().join(dataset).join("data.json"),
                &json!([{"name": "ASSET", "hash": 1}]),
            )?;
        }
        write_file(
            &dir.path().join("natives/natives.json"),
            &json!({"TRIAL":{"0xFF":{"name":"TRY"}}}),
        )?;
        write_file(
            &dir.path().join("natives/cfx.json"),
            &json!({"CFX":{"0xAA":{"name":"DEMO"}}}),
        )?;
        let controls = dir.path().join("controls/data.json");
        let legacy =
            json!([{"name":"MISSING", "hash":"0x11111111"}, {"name":"OLD", "hash":"0x22222222"}]);
        let current = json!([{"name":"NEW", "hash":"0x22222222"}]);
        write_file(&controls, &legacy)?;
        let snap = Snapshot {
            dir,
            version: "v1".into(),
            updated: "2026-01-01T00:00:00Z".into(),
            expected: 7,
        };
        let p = snap.dir.path();
        assert!(engine.restore_download(p)?.is_some());
        assert!(engine.restore_download(p)?.is_none());
        write_file(&controls, &current)?;
        for _ in 0..2 {
            let result = engine.ingest(p, Some(&snap))?;
            assert_eq!(result.retained_controls, 1);
            assert_eq!(result.controls, 2);
            assert_eq!(engine.lookup_exact("0x22222222")?.unwrap().name, "NEW");
            assert_eq!(engine.lookup_exact("0x11111111")?.unwrap().name, "MISSING");
        }
        write_file(&controls, &legacy)?;
        engine.ingest_from_data_dir(p)?;
        write_file(&controls, &current)?;
        let result = engine.ingest(p, Some(&snap))?;
        assert_eq!(result.retained_controls, 0);
        assert_eq!(result.controls, 1);
        assert!(engine.lookup_exact("0x11111111")?.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires public RedLookup API access"]
    fn production_snapshot_works_offline_after_reopening() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("cache.db");
        let live = RedLookupEngine::open(path.clone())?;
        let stats = refresh(&live)?;
        ensure!(stats.natives > 7_000 && stats.total > 25_000 && stats.controls > 500);
        ensure!(stats.source_dir.is_none());
        println!(
            "API v1 cached {} entries including {} natives and {} controls",
            stats.total, stats.natives, stats.controls
        );
        drop(live);
        let offline = RedLookupEngine::open(path)?;
        assert_eq!(
            offline.lookup_exact("0x4EDE34FBADD967A6")?.unwrap().name,
            "WAIT"
        );
        assert_eq!(
            offline
                .lookup_exact("0x4CC0E2FE")?
                .unwrap()
                .key_hint
                .as_deref(),
            Some("B")
        );
        assert!(!offline.search("mustang", Some("ped"), None, 2)?.is_empty());
        let n: i64 = offline.conn.lock().unwrap().query_row(
            "SELECT COUNT(*) FROM entries WHERE kind='native' AND length(examples_json)>4",
            [],
            |r| r.get(0),
        )?;
        println!("Preserved {n} sets of Cfx examples.");
        ensure!(n > 0);
        Ok(())
    }
}
