//! Layout shared by the public API importer and optional local data folders.

use std::fs;
use std::path::Path;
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
