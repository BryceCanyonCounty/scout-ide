//! Where the RedLookup reference data comes from.
//!
//! A copy ships inside the app so lookups, hash checks and autocomplete work on first
//! launch with no network. "Reload Data" can fetch a newer copy from redlookup.com.

use anyhow::{bail, Context, Result};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

/// Published copy of the data. Same folder layout as the bundled copy.
pub const DATA_BASE_URL: &str = "https://redlookup.com/data";

/// Every file the index is built from, relative to the data folder.
pub const DATA_FILES: &[&str] = &[
    "natives/natives.json",
    "natives/cfx.json",
    "objects/data.json",
    "peds/data.json",
    "vehicles/data.json",
    "blips/data.json",
    "controls/data.json",
];

/// Credits and exact upstream versions of the data. Also used to tell two copies apart.
pub const SOURCES_FILE: &str = "sources.json";

/// No single data file is anywhere near this; anything larger is not the real thing.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// True when the folder holds every file the index needs.
pub fn is_complete(dir: &Path) -> bool {
    DATA_FILES.iter().all(|rel| dir.join(rel).is_file())
}

/// A string that changes whenever the data does (the upstream commits it was built from).
pub fn version_of(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join(SOURCES_FILE))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Download the newest data into `dest`, replacing what is there only once every file has
/// arrived and parsed as JSON. A failed download leaves the old copy untouched.
pub fn download_latest(dest: &Path) -> Result<()> {
    let staging = dest.with_extension("downloading");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;

    let result = (|| -> Result<()> {
        for rel in DATA_FILES.iter().chain(std::iter::once(&SOURCES_FILE)) {
            let url = format!("{}/{}", DATA_BASE_URL, rel);
            let resp = ureq::get(&url)
                .timeout(Duration::from_secs(60))
                .call()
                .with_context(|| format!("Could not download {}", rel))?;
            let mut bytes = Vec::new();
            resp.into_reader()
                .take(MAX_FILE_BYTES + 1)
                .read_to_end(&mut bytes)
                .with_context(|| format!("The download of {} was cut short", rel))?;
            if bytes.len() as u64 > MAX_FILE_BYTES {
                bail!("{} is far larger than expected, so it was not used", rel);
            }
            serde_json::from_slice::<serde_json::Value>(&bytes)
                .with_context(|| format!("{} did not arrive as valid data", rel))?;
            let target = staging.join(rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, &bytes)?;
        }
        Ok(())
    })();

    if let Err(e) = result {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }

    let _ = fs::remove_dir_all(dest);
    fs::rename(&staging, dest).context("Could not put the downloaded data in place")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The copy that ships with the app must be whole, or a fresh install has no data.
    #[test]
    fn the_bundled_copy_is_complete() {
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("redlookup-data");
        assert!(is_complete(&bundled), "missing data files under {}", bundled.display());
        assert!(version_of(&bundled).is_some(), "missing {}", SOURCES_FILE);
    }

    #[test]
    fn an_incomplete_folder_is_not_accepted() {
        let dir = std::env::temp_dir().join(format!("scout_rl_incomplete_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("natives")).unwrap();
        fs::write(dir.join("natives").join("natives.json"), "{}").unwrap();
        assert!(!is_complete(&dir));
        assert!(version_of(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Network test: run with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn the_published_copy_downloads_and_is_complete() {
        let dir = std::env::temp_dir().join(format!("scout_rl_download_{}", std::process::id()));
        download_latest(&dir).unwrap();
        assert!(is_complete(&dir));
        assert!(version_of(&dir).is_some());
        let _ = fs::remove_dir_all(&dir);
    }
}
