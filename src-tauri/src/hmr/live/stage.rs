//! A probe is present only for the resource reload. Keep a sealed recovery journal
//! outside the project until the original has been restored. Never replace a newer edit.
use crate::workspace::atomic_write;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) const PREFIX: &str = "local __scout_live_point=";

#[derive(Serialize, Deserialize)]
struct Journal {
    path: PathBuf,
    source: String,
    staged: [u8; 32],
}

#[cfg(windows)]
fn write_record(path: &Path, record: &Journal) -> Result<()> {
    let data = crate::secrets::store::seal(&serde_json::to_vec(record)?)?;
    atomic_write(path, &data)
}
#[cfg(windows)]
fn read_record(path: &Path) -> Result<Journal> {
    let bytes = crate::secrets::store::unseal(&fs::read(path)?)
        .context("Cannot decrypt the live debugger recovery file.")?;
    Ok(serde_json::from_slice(&bytes)?)
}
#[cfg(not(windows))]
fn write_record(_: &Path, _: &Journal) -> Result<()> {
    anyhow::bail!("Encrypted live recovery requires Windows.")
}
#[cfg(not(windows))]
fn read_record(_: &Path) -> Result<Journal> {
    anyhow::bail!("Encrypted live recovery requires Windows.")
}

pub(super) fn install(journal: &Path, path: &Path, source: &str, generated: &str) -> Result<()> {
    ensure!(
        !journal.try_exists()?,
        "An interrupted debug reload needs recovery first."
    );
    ensure!(
        path.symlink_metadata()?.is_file() && path.canonicalize()? == path,
        "Reopen this file from its resource before attaching."
    );
    ensure!(generated.starts_with(PREFIX), "Missing live probe.");
    let entry = Journal {
        path: path.to_owned(),
        source: source.to_string(),
        staged: Sha256::digest(generated.as_bytes()).into(),
    };
    write_record(journal, &entry)?;
    let result = (|| {
        ensure!(
            fs::read(path)? == source.as_bytes(),
            "The file changed on disk. Reload it before debugging."
        );
        atomic_write(path, generated.as_bytes())
    })();
    if result.is_err() {
        let _ = fs::remove_file(journal);
    }
    result
}

pub(super) fn restore(journal: &Path) -> Result<()> {
    if !journal.try_exists()? {
        return Ok(());
    }
    let record = read_record(journal)?;
    let disk = fs::read(&record.path).ok();
    if disk.as_deref() != Some(record.source.as_bytes()) {
        let matches = disk
            .as_ref()
            .is_some_and(|bytes| <[u8; 32]>::from(Sha256::digest(bytes)) == record.staged);
        if !matches || record.path.canonicalize()? != record.path {
            anyhow::bail!("The file changed during attach. Your current file was kept. Recover the original as a separate copy before debugging again.");
        }
        atomic_write(&record.path, record.source.as_bytes())?;
    }
    fs::remove_file(journal)?;
    Ok(())
}

/// Only invoked when explicitly requested by the user after conflicting external changes.
pub(super) fn export_conflict(journal: &Path) -> Result<String> {
    use std::io::Write;
    let record = read_record(journal)?;
    let file = record.path.with_extension(format!(
        "lua.{}.recovered.txt",
        &super::super::generate_token()[..10]
    ));
    let mut handle = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)?;
    handle.write_all(record.source.as_bytes())?;
    handle.sync_all()?;
    fs::remove_file(journal)?;
    Ok(file.display().to_string())
}

#[cfg(all(test, windows))]
#[test]
fn crash_recovery_is_exact_and_preserves_an_intervening_save() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.lua");
    let journal = dir.path().join("debug.bin");
    let before = "-- original\r\nlocal n=365\r\n";
    fs::write(&file, before).unwrap();
    let file = file.canonicalize().unwrap();
    install(&journal, &file, before, PREFIX).unwrap();
    assert!(!String::from_utf8_lossy(&fs::read(&journal).unwrap()).contains("365\r\n"));
    restore(&journal).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
    install(&journal, &file, before, PREFIX).unwrap();
    fs::write(&file, "later").unwrap();
    assert!(restore(&journal).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "later");
    let copy = export_conflict(&journal).unwrap();
    assert_eq!(fs::read_to_string(copy).unwrap(), before);
    assert!(!journal.exists());
}
