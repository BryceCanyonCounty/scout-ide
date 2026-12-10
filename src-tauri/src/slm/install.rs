//! One-click install of the built-in model: the model file and the runtime that runs it.
//!
//! Nothing here hard-codes a build number or a checksum. The runtime is whatever build
//! llama.cpp's current stable release points at, and the model file is whatever the model
//! repository currently serves; both publish a SHA-256 that every download is checked
//! against before it is put in place.

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Public Hugging Face repository that publishes the built-in model, as "owner/name".
/// An empty value switches the download off: the app then installs the runtime only and
/// shows the by-hand instructions for the model file.
pub const SCOUT_MODEL_REPO: &str = "BCCScripts/scout-1";
/// File inside that repository (and the name the app looks for on disk).
pub const SCOUT_MODEL_FILE: &str = "scout-1-q4_k_m.gguf";

const LLAMA_RELEASES_API: &str = "https://api.github.com/repos/ggml-org/llama.cpp/releases";
/// Vulkan build: one download that uses NVIDIA, AMD and Intel graphics cards alike and
/// falls back to the processor when there is none.
const RUNTIME_VARIANT: &str = "bin-win-vulkan-x64.zip";
const USER_AGENT: &str = "scout-ide";

#[derive(Debug, Clone, Serialize)]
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

pub fn models_dir() -> Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("Could not find this PC's app data folder.")?
        .join("scout-ide")
        .join("models"))
}

pub fn bin_dir() -> Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("Could not find this PC's app data folder.")?
        .join("scout-ide")
        .join("bin"))
}

fn agent() -> ureq::Agent {
    // No overall timeout: the model is several gigabytes. A stalled connection still
    // ends, because each read has its own limit.
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .user_agent(USER_AGENT)
        .build()
}

fn get_json(url: &str) -> Result<Value> {
    match agent().get(url).set("Accept", "application/json").call() {
        Ok(resp) => Ok(resp.into_json()?),
        Err(ureq::Error::Status(code, _)) => Err(anyhow!("The download site answered with an error ({code}).")),
        Err(_) => Err(anyhow!("Could not reach the download site. Check your internet connection.")),
    }
}

fn assets(release: &Value) -> Vec<Value> {
    release
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
}

fn runtime_asset_in(release: &Value) -> Option<Download> {
    assets(release).into_iter().find_map(|a| {
        let name = a.get("name")?.as_str()?;
        if !(name.starts_with("llama-") && name.ends_with(RUNTIME_VARIANT)) {
            return None;
        }
        Some(Download {
            name: name.to_string(),
            url: a.get("browser_download_url")?.as_str()?.to_string(),
            size: a.get("size")?.as_u64()?,
            sha256: a
                .get("digest")
                .and_then(|d| d.as_str())
                .and_then(|d| d.strip_prefix("sha256:"))
                .unwrap_or("")
                .to_ascii_lowercase(),
        })
    })
}

/// llama.cpp's stable release carries a small `nightly-tag.txt` naming the build its
/// binaries live under. Follow it; if the layout ever changes back, take the binaries
/// from the stable release itself.
pub fn resolve_runtime() -> Result<Download> {
    let latest = get_json(&format!("{LLAMA_RELEASES_API}/latest"))?;
    if let Some(found) = runtime_asset_in(&latest) {
        return Ok(found);
    }
    let pointer_url = assets(&latest)
        .into_iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()) == Some("nightly-tag.txt"))
        .and_then(|a| a.get("browser_download_url").and_then(|u| u.as_str()).map(str::to_string))
        .context("The runtime's download page has changed. Install it by hand for now.")?;
    let tag = agent()
        .get(&pointer_url)
        .call()
        .map_err(|_| anyhow!("Could not reach the download site. Check your internet connection."))?
        .into_string()?;
    let tag = tag.trim();
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        bail!("The runtime's download page has changed. Install it by hand for now.");
    }
    let release = get_json(&format!("{LLAMA_RELEASES_API}/tags/{tag}"))?;
    runtime_asset_in(&release)
        .context("This runtime build has no download for Windows. Install it by hand for now.")
}

/// Ask the model repository for the file's size and checksum.
pub fn resolve_model() -> Result<Download> {
    if SCOUT_MODEL_REPO.is_empty() {
        bail!("The built-in model is not available to download yet.");
    }
    let tree = get_json(&format!(
        "https://huggingface.co/api/models/{SCOUT_MODEL_REPO}/tree/main"
    ))?;
    let entry = tree
        .as_array()
        .and_then(|files| {
            files
                .iter()
                .find(|f| f.get("path").and_then(|p| p.as_str()) == Some(SCOUT_MODEL_FILE))
        })
        .with_context(|| format!("{SCOUT_MODEL_FILE} is not in the model repository."))?;
    Ok(Download {
        name: SCOUT_MODEL_FILE.to_string(),
        url: format!("https://huggingface.co/{SCOUT_MODEL_REPO}/resolve/main/{SCOUT_MODEL_FILE}"),
        size: entry
            .pointer("/lfs/size")
            .or_else(|| entry.get("size"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        sha256: entry
            .pointer("/lfs/oid")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase(),
    })
}

pub fn plan(model_present: bool, runtime_present: bool) -> Result<InstallPlan> {
    let model_downloadable = !SCOUT_MODEL_REPO.is_empty();
    Ok(InstallPlan {
        runtime: if runtime_present { None } else { Some(resolve_runtime()?) },
        model: if model_present || !model_downloadable {
            None
        } else {
            Some(resolve_model()?)
        },
        model_downloadable,
    })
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
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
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
    if dl.sha256.len() != 64 {
        bail!("The download site did not publish a checksum for {}, so it was not downloaded.", dl.name);
    }
    if !dl.url.starts_with("https://") {
        bail!("Refusing to download over an insecure connection.");
    }
    let parent = dest.parent().context("Bad install folder.")?;
    fs::create_dir_all(parent).with_context(|| format!("Could not create {}", parent.display()))?;
    let part_path = dest.with_file_name(format!(
        "{}.part",
        dest.file_name().and_then(|n| n.to_str()).unwrap_or("download")
    ));

    let mut have = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
    if dl.size > 0 && have > dl.size {
        have = 0; // leftover from a different file
    }

    if dl.size == 0 || have < dl.size {
        let mut req = agent().get(&dl.url);
        if have > 0 {
            req = req.set("Range", &format!("bytes={have}-"));
        }
        let resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(code, _)) => bail!("The download site answered with an error ({code})."),
            Err(_) => bail!("Could not reach the download site. Check your internet connection."),
        };
        let resumed = have > 0 && resp.status() == 206;
        if !resumed {
            have = 0;
        }
        let mut out = OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(&part_path)
            .with_context(|| format!("Could not write to {}", part_path.display()))?;

        let mut reader = resp.into_reader();
        let mut buf = vec![0u8; 256 * 1024];
        let mut last_tick = Instant::now() - Duration::from_secs(1);
        loop {
            if cancel.load(Ordering::Relaxed) {
                // Keep the partial file: the next install picks up where this one stopped.
                bail!("Install cancelled.");
            }
            let n = reader
                .read(&mut buf)
                .map_err(|_| anyhow!("The download was interrupted. Press Install again to continue it."))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])
                .context("Could not save the download. Is the disk full?")?;
            have += n as u64;
            if last_tick.elapsed() >= Duration::from_millis(200) {
                last_tick = Instant::now();
                on_progress(InstallProgress {
                    part: part.into(),
                    phase: "downloading".into(),
                    received: have,
                    total: dl.size,
                });
            }
        }
        out.flush()?;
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
        bail!("The download of {} was damaged, so it was thrown away. Press Install to try again.", dl.name);
    }
    if dest.exists() {
        fs::remove_file(dest).ok();
    }
    fs::rename(&part_path, dest).with_context(|| format!("Could not move the download to {}", dest.display()))?;
    Ok(())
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
        let Some(safe) = entry.enclosed_name() else { continue };
        let Some(file_name) = safe.file_name().map(|n| n.to_owned()) else { continue };
        let lower = file_name.to_string_lossy().to_ascii_lowercase();
        if !(lower.ends_with(".exe") || lower.ends_with(".dll")) {
            continue;
        }
        let target = dir.join(&file_name);
        let mut out = File::create(&target).with_context(|| {
            format!("Could not write {}. If the model is running, stop it first.", target.display())
        })?;
        std::io::copy(&mut entry, &mut out)?;
        written += 1;
    }
    Ok(written)
}

pub fn install_runtime(cancel: &AtomicBool, on_progress: &dyn Fn(InstallProgress)) -> Result<()> {
    let dl = resolve_runtime()?;
    let dir = bin_dir()?;
    let zip_path = dir.join(&dl.name);
    download_verified("runtime", &dl, &zip_path, cancel, on_progress)?;
    on_progress(InstallProgress {
        part: "runtime".into(),
        phase: "unpacking".into(),
        received: dl.size,
        total: dl.size,
    });
    let result = unpack_runtime(&zip_path, &dir);
    let _ = fs::remove_file(&zip_path);
    result?;
    if !dir.join("llama-server.exe").is_file() {
        bail!("The runtime download did not contain llama-server.exe.");
    }
    on_progress(InstallProgress {
        part: "runtime".into(),
        phase: "done".into(),
        received: dl.size,
        total: dl.size,
    });
    Ok(())
}

pub fn install_model(cancel: &AtomicBool, on_progress: &dyn Fn(InstallProgress)) -> Result<()> {
    let dl = resolve_model()?;
    let dest = models_dir()?.join(SCOUT_MODEL_FILE);
    download_verified("model", &dl, &dest, cancel, on_progress)?;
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
        let dir = std::env::temp_dir().join(format!("scout-install-test-{tag}-{}", std::process::id()));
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
        let dl = Download { name: "x.zip".into(), url: "https://example.com/x.zip".into(), size: 1, sha256: String::new() };
        let dir = temp_dir("nosum");
        let err = download_verified("runtime", &dl, &dir.join("x.zip"), &AtomicBool::new(false), &|_| {}).unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("checksum"));
    }

    /// Hits the network (GitHub's public API, a few kilobytes; nothing is installed).
    #[test]
    #[ignore]
    fn finds_the_current_runtime_download() {
        let dl = resolve_runtime().expect("runtime resolves");
        assert!(dl.name.ends_with(RUNTIME_VARIANT));
        assert!(dl.url.starts_with("https://github.com/ggml-org/llama.cpp/releases/download/"));
        assert_eq!(dl.sha256.len(), 64);
        assert!(dl.size > 5_000_000);
    }

    /// Hits the network (Hugging Face's public API, a few kilobytes; nothing is installed).
    #[test]
    #[ignore]
    fn finds_the_published_model() {
        let dl = resolve_model().expect("model resolves");
        assert_eq!(dl.name, SCOUT_MODEL_FILE);
        assert_eq!(dl.url, format!("https://huggingface.co/{SCOUT_MODEL_REPO}/resolve/main/{SCOUT_MODEL_FILE}"));
        assert_eq!(dl.sha256.len(), 64, "Hugging Face publishes the file's SHA-256");
        assert!(dl.size > 1_000_000_000);
    }

    /// Downloads the whole model (several gigabytes) into a temporary folder, through the same
    /// code the Install button uses, and checks it against the published SHA-256.
    /// Run by hand after uploading a new model: `cargo test downloads_the_published_model -- --ignored`
    #[test]
    #[ignore]
    fn downloads_the_published_model() {
        let dl = resolve_model().expect("model resolves");
        let dir = temp_dir("model");
        let dest = dir.join(SCOUT_MODEL_FILE);
        download_verified("model", &dl, &dest, &AtomicBool::new(false), &|_| {}).expect("download verifies");
        assert_eq!(fs::metadata(&dest).unwrap().len(), dl.size);
        assert!(!dir.join(format!("{SCOUT_MODEL_FILE}.part")).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
