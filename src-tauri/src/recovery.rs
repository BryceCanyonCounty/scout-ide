//! The recovery store is local to one Windows account. Never persist drafts in the workspace.
use std::path::PathBuf;

fn path() -> PathBuf {
    super::app_data_root().join(if cfg!(debug_assertions) {
        "drafts-dev.bin"
    } else {
        "drafts.bin"
    })
}

#[tauri::command(async)]
pub fn save_recovery(snapshot: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        if snapshot.len() > 64 * 1024 * 1024 {
            return Err("Recovery data exceeds 64 MiB. Save large files first.".into());
        }
        let sealed = crate::secrets::store::seal(snapshot.as_bytes()).map_err(|e| e.to_string())?;
        crate::workspace::atomic_write(&path(), &sealed).map_err(|e| format!("{e:#}"))
    }
    #[cfg(not(windows))]
    {
        let _ = snapshot;
        Err("Encrypted recovery requires Windows.".into())
    }
}

#[tauri::command(async)]
pub fn load_recovery() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        let data = match std::fs::read(path()) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let bytes = crate::secrets::store::unseal(&data)
            .ok_or("Could not decrypt the previous session.")?;
        return String::from_utf8(bytes)
            .map(Some)
            .map_err(|e| e.to_string());
    }
    #[cfg(not(windows))]
    Ok(None)
}
