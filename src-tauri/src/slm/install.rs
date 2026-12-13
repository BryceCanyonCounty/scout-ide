//! Optional local inference. The plan is compiled into the app so a plan and
//! its download use identical bytes, even offline or after a new upstream release.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Deserialize)]
pub(super) struct Release {
    pub model: Download,
    pub runtime: Download,
}

pub(super) static RELEASE: once_cell::sync::Lazy<Release> = once_cell::sync::Lazy::new(|| {
    serde_json::from_str(include_str!("../../local-model.json"))
        .expect("valid Scout model manifest")
});

pub(super) const RUNTIME_DIR: &str = "llama-b13051";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Download {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lower-case hex SHA-256 published by the host.
    pub sha256: String,
}

/// What an install would fetch right now. A part that is already on disk is `None`.
#[derive(Debug, Clone, Serialize)]
pub struct InstallPlan {
    pub runtime: Option<Download>,
    pub model: Option<Download>,
    /// False when no model repository is configured, so the model has to be added by hand.
    pub model_downloadable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallProgress {
    /// "runtime" | "model"
    pub part: String,
    /// "downloading" | "verifying" | "unpacking" | "done"
    pub phase: String,
    pub received: u64,
    pub total: u64,
}

pub(super) fn models_dir() -> PathBuf {
    crate::app_data_root().join("models")
}

pub(super) fn bin_dir() -> PathBuf {
    crate::app_data_root().join("bin")
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .https_only(true)
        .user_agent("scout-ide")
        .build()
}

pub fn plan(model_present: bool, runtime_present: bool) -> Result<InstallPlan> {
    Ok(InstallPlan {
        runtime: (!runtime_present).then(|| RELEASE.runtime.clone()),
        model: (!model_present).then(|| RELEASE.model.clone()),
        model_downloadable: true,
    })
}

#[cfg(windows)]
fn available_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    // The directory is NUL terminated and the output pointer is valid for the call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(not(windows))]
fn available_space(_: &Path) -> Option<u64> {
    None
}

fn check_space(free: Option<u64>, size: u64, have: u64, runtime: bool) -> Result<()> {
    let required = size.saturating_sub(have) + if runtime { 350_000_000 } else { 10_000_000 };
    if free.is_some_and(|available| available < required) {
        bail!("Low disk space. Free at least {} MB on the drive with your app data, then try again. Installed files are unchanged.", required.div_ceil(1_000_000));
    }
    Ok(())
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "Install cancelled.");
    Ok(())
}

fn sha256_of(path: &Path, cancel: &AtomicBool) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("Install cancelled.");
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Download to `<dest>.part`, resuming a partial file when the host allows it, check the
/// SHA-256, and only then move it to `dest`. A failed or cancelled download never leaves
/// a file under the real name.
fn download_verified(
    part: &str,
    dl: &Download,
    dest: &Path,
    cancel: &AtomicBool,
    on_progress: &dyn Fn(InstallProgress),
) -> Result<()> {
    ensure!(
        dl.sha256.len() == 64 && dl.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
        "The download has no valid checksum."
    );
    ensure!(
        dl.url.starts_with("https://") && dl.size > 0,
        "Invalid download source."
    );
    check_cancel(cancel)?;
    let parent = dest.parent().context("Bad install folder.")?;
    fs::create_dir_all(parent)?;
    if dest.try_exists()? {
        ensure!(dest.is_file() && !dest.is_symlink() && fs::metadata(dest)?.len() == dl.size
            && sha256_of(dest, cancel)? == dl.sha256,
            "A different file already exists in the download folder. Move it to a safe place and try again.");
        return Ok(());
    }
    let part_path = dest.with_file_name(format!("{}.part", dl.name));
    ensure!(!part_path.is_symlink(), "Choose a regular download folder.");
    let mut have = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
    if have > dl.size {
        fs::remove_file(&part_path)?;
        have = 0;
    }
    check_space(available_space(parent), dl.size, have, part == "runtime")?;
    if have < dl.size {
        let mut req = agent().get(&dl.url).set("Accept-Encoding", "identity");
        if have > 0 {
            req = req.set("Range", &format!("bytes={have}-"));
        }
        let resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(code, _)) => {
                bail!("The download site answered with an error ({code}).")
            }
            Err(_) => bail!("Could not reach the download site. Check your internet connection."),
        };
        let offset = resume_offset(resp.status(), resp.header("Content-Range"), have, dl.size)?;
        if offset == 0 && have != 0 {
            check_space(available_space(parent), dl.size, 0, part == "runtime")?;
            fs::remove_file(&part_path)?;
        }
        let mut out = OpenOptions::new()
            .write(true)
            .append(offset != 0)
            .create_new(offset == 0)
            .open(&part_path)
            .context("Could not save the download. Check the app data folder.")?;
        ensure!(
            out.metadata()?.len() == offset,
            "Another download is using this file."
        );
        have = receive(
            &mut resp.into_reader(),
            &mut out,
            offset,
            dl.size,
            cancel,
            &|received| {
                on_progress(InstallProgress {
                    part: part.into(),
                    phase: "downloading".into(),
                    received,
                    total: dl.size,
                })
            },
        )?;
        out.sync_all()?;
    }
    on_progress(InstallProgress {
        part: part.into(),
        phase: "verifying".into(),
        received: have,
        total: dl.size,
    });
    let actual = sha256_of(&part_path, cancel)?;
    if actual != dl.sha256 {
        let _ = fs::remove_file(&part_path);
        bail!(
            "The download of {} was damaged, so it was thrown away. Press Install to try again.",
            dl.name
        );
    }
    check_cancel(cancel)?;
    // Commit without replacing an existing model, even if another process
    // finished its own install while this download was in progress.
    ensure!(
        !dest.try_exists()?,
        "A file appeared in the install folder. Try again."
    );
    fs::rename(&part_path, dest).context("Could not finish the download.")?;
    Ok(())
}

fn resume_offset(status: u16, range: Option<&str>, have: u64, size: u64) -> Result<u64> {
    if status == 200 {
        return Ok(0);
    }
    let expected = format!("bytes {have}-{}/{size}", size - 1);
    ensure!(
        status == 206 && range == Some(expected.as_str()),
        "The download server sent the wrong range. Retry to resume."
    );
    Ok(have)
}

fn receive(
    reader: &mut dyn Read,
    out: &mut dyn Write,
    mut have: u64,
    size: u64,
    cancel: &AtomicBool,
    progress: &dyn Fn(u64),
) -> Result<u64> {
    let mut buf = vec![0u8; 256 * 1024];
    let mut last_tick = Instant::now() - Duration::from_secs(1);
    loop {
        check_cancel(cancel)?;
        let n = reader
            .read(&mut buf)
            .context("Download interrupted. Retry to resume.")?;
        if n == 0 {
            break;
        }
        ensure!(
            n as u64 <= size - have,
            "Download exceeds the expected size."
        );
        out.write_all(&buf[..n])
            .context("Could not save the download. Is the disk full?")?;
        have += n as u64;
        if last_tick.elapsed() >= Duration::from_millis(200) || have == size {
            last_tick = Instant::now();
            progress(have);
        }
    }
    out.flush()?;
    ensure!(have == size, "Download interrupted. Retry to resume.");
    Ok(have)
}

/// Unpack every program file from the runtime zip straight into `dir`. Folders inside
/// the zip are flattened, and anything trying to escape the folder is skipped.
fn unpack_runtime(zip_path: &Path, dir: &Path) -> Result<usize> {
    let mut archive = zip::ZipArchive::new(File::open(zip_path)?)
        .context("The runtime download is not a valid zip file.")?;
    let mut written = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let Some(safe) = entry.enclosed_name() else {
            continue;
        };
        let Some(file_name) = safe.file_name().map(|n| n.to_owned()) else {
            continue;
        };
        let lower = file_name.to_string_lossy().to_ascii_lowercase();
        if !(lower.ends_with(".exe") || lower.ends_with(".dll")) {
            continue;
        }
        let target = dir.join(&file_name);
        let mut out = File::create(&target).with_context(|| {
            format!(
                "Could not write {}. If the model is running, stop it first.",
                target.display()
            )
        })?;
        std::io::copy(&mut entry, &mut out)?;
        written += 1;
    }
    Ok(written)
}

pub fn install_runtime(cancel: &AtomicBool, on_progress: &dyn Fn(InstallProgress)) -> Result<()> {
    let dl = &RELEASE.runtime;
    let dir = bin_dir();
    let zip_path = dir.join(&dl.name);
    download_verified("runtime", dl, &zip_path, cancel, on_progress)?;
    on_progress(InstallProgress {
        part: "runtime".into(),
        phase: "unpacking".into(),
        received: dl.size,
        total: dl.size,
    });
    let stage = tempfile::Builder::new()
        .prefix("runtime-")
        .tempdir_in(&dir)?;
    unpack_runtime(&zip_path, stage.path())?;
    ensure!(
        stage.path().join("llama-server.exe").is_file(),
        "The runtime download did not contain llama-server.exe."
    );
    check_cancel(cancel)?;
    fs::rename(stage.path(), dir.join(RUNTIME_DIR))
        .context("Could not activate the runtime. Check the app data folder.")?;
    let _ = fs::remove_file(&zip_path);
    on_progress(InstallProgress {
        part: "runtime".into(),
        phase: "done".into(),
        received: dl.size,
        total: dl.size,
    });
    Ok(())
}

pub(super) fn install_model(
    dest: &Path,
    cancel: &AtomicBool,
    on_progress: &dyn Fn(InstallProgress),
) -> Result<()> {
    let dl = &RELEASE.model;
    download_verified("model", dl, dest, cancel, on_progress)?;
    on_progress(InstallProgress {
        part: "model".into(),
        phase: "done".into(),
        received: dl.size,
        total: dl.size,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("scout-install-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn unpacks_only_programs_and_flattens_folders() {
        let dir = temp_dir("zip");
        let zip_path = dir.join("runtime.zip");
        {
            let mut zw = zip::ZipWriter::new(File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("build/bin/llama-server.exe", opts).unwrap();
            zw.write_all(b"exe").unwrap();
            zw.start_file("ggml.dll", opts).unwrap();
            zw.write_all(b"dll").unwrap();
            zw.start_file("README.md", opts).unwrap();
            zw.write_all(b"readme").unwrap();
            zw.start_file("../escape.exe", opts).unwrap();
            zw.write_all(b"nope").unwrap();
            zw.finish().unwrap();
        }
        let out = dir.join("bin");
        fs::create_dir_all(&out).unwrap();
        let n = unpack_runtime(&zip_path, &out).unwrap();
        assert_eq!(n, 2);
        assert!(out.join("llama-server.exe").is_file());
        assert!(out.join("ggml.dll").is_file());
        assert!(!out.join("README.md").exists());
        assert!(!dir.join("escape.exe").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn checksum_matches_a_known_value() {
        let dir = temp_dir("sha");
        let p = dir.join("abc.txt");
        fs::write(&p, b"abc").unwrap();
        assert_eq!(
            sha256_of(&p, &AtomicBool::new(false)).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_a_download_without_a_checksum() {
        let dl = Download {
            name: "x.zip".into(),
            url: "https://example.com/x.zip".into(),
            size: 1,
            sha256: String::new(),
        };
        let dir = temp_dir("nosum");
        let err = download_verified(
            "runtime",
            &dl,
            &dir.join("x.zip"),
            &AtomicBool::new(false),
            &|_| {},
        )
        .unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("checksum"));
    }

    #[test]
    fn plan_is_offline_and_immutable() {
        let full = plan(false, false).unwrap();
        let model = full.model.unwrap();
        assert_eq!(model.size, 3_293_300_896);
        assert!(model
            .url
            .contains("/df259e49e60d2917e2be1dfcb0c376dbdf00a5e1/"));
        assert_eq!(model.sha256.len(), 64);
        let runtime = full.runtime.unwrap();
        assert!(runtime.url.ends_with(&format!("/b13051/{}", runtime.name)));
        assert_eq!(runtime.sha256.len(), 64);
        assert!(plan(true, true).unwrap().model.is_none());
        assert!(plan(true, true).unwrap().runtime.is_none());
    }

    #[test]
    fn interrupted_stream_keeps_the_partial_and_checks_the_range() {
        let cancel = AtomicBool::new(false);
        let mut out = Vec::new();
        assert!(receive(&mut &b"abc"[..], &mut out, 0, 6, &cancel, &|_| {}).is_err());
        assert_eq!(out, b"abc");
        assert_eq!(resume_offset(200, None, 3, 6).unwrap(), 0);
        assert_eq!(resume_offset(206, Some("bytes 3-5/6"), 3, 6).unwrap(), 3);
        assert!(resume_offset(206, Some("bytes 1-5/6"), 3, 6).is_err());
        receive(&mut &b"def"[..], &mut out, 3, 6, &cancel, &|_| {}).unwrap();
        assert_eq!(out, b"abcdef");
        assert!(receive(&mut &b"x"[..], &mut out, 6, 6, &cancel, &|_| {}).is_err());
        assert!(check_space(Some(1), 6, 3, false).is_err());
        assert!(check_space(Some(10_000_003), 6, 3, false).is_ok());
    }

    #[test]
    fn cancel_corruption_retry_and_existing_file_are_safe() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dest = dir.path().join("trial.gguf");
        let partial = dir.path().join("trial.gguf.part");
        let cancel = AtomicBool::new(false);
        let dl = Download {
            name: "trial.gguf".into(),
            url: "https://example.org/test".into(),
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        fs::write(&partial, b"abc")?;
        let result = download_verified("model", &dl, &dest, &cancel, &|_| {
            cancel.store(true, Ordering::Relaxed)
        });
        assert!(result.is_err() && partial.is_file() && !dest.exists());
        cancel.store(false, Ordering::Relaxed);
        fs::write(&partial, b"xyz")?;
        assert!(download_verified("model", &dl, &dest, &cancel, &|_| {}).is_err());
        assert!(!dest.exists() && !partial.exists());
        fs::write(&partial, b"abc")?;
        download_verified("model", &dl, &dest, &cancel, &|_| {})?;
        assert_eq!(fs::read(&dest)?, b"abc");
        fs::write(&dest, b"xyz")?;
        assert!(download_verified("model", &dl, &dest, &cancel, &|_| {}).is_err());
        assert_eq!(fs::read(&dest)?, b"xyz");
        Ok(())
    }

    /// Downloads the whole model (several gigabytes) into a temporary folder, through the same
    /// code the Install button uses, and checks it against the published SHA-256.
    /// Run by hand after uploading a new model: `cargo test downloads_the_published_model -- --ignored`
    #[test]
    #[ignore]
    fn downloads_the_published_model() {
        let dl = RELEASE.model.clone();
        let dir = temp_dir("model");
        let dest = dir.join(&dl.name);
        download_verified("model", &dl, &dest, &AtomicBool::new(false), &|_| {})
            .expect("download verifies");
        assert_eq!(fs::metadata(&dest).unwrap().len(), dl.size);
        assert!(!dir.join(format!("{}.part", dl.name)).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
