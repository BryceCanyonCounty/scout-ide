pub mod install;
mod releases;
mod selection;
use releases::Library;
pub use releases::{InstallAction, ReleaseState};
pub use selection::LocalProgress;
use selection::{Runtime, Selection};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

pub const SLM_PORT: u16 = 47322;

pub(crate) fn local_api() -> String {
    format!("http://127.0.0.1:{SLM_PORT}/v1")
}

fn session_key() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("Cannot secure the local model session."))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[test]
fn credentials_are_per_launch_and_unavailable_when_stopped() {
    let first = session_key().unwrap();
    assert!(first.len() == 64 && first.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(first != session_key().unwrap());
    assert!(SlmManager::new().session_key().is_err());
}

const VC_HELP: &str = "Local AI needs Microsoft Visual C++ v14 (x64). Open Settings → Models, install or repair the x64 Redistributable, then start Scout 1 again. Your model download is saved.";

// Check the pinned x64 server's dependencies without executing or loading DLLs.
fn missing_vc_files(dir: &std::path::Path, system: &std::path::Path) -> bool {
    ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]
        .iter()
        .any(|name| !dir.join(name).is_file() && !system.join(name).is_file())
}

fn needs_vc_runtime(server: Option<&std::path::Path>) -> bool {
    if !cfg!(target_os = "windows") { return false; }
    let Some(windows) = std::env::var_os("SystemRoot") else { return false };
    let pinned = install::bin_dir().join(install::RUNTIME_DIR);
    let dir = server.and_then(|file| file.parent()).unwrap_or(&pinned);
    missing_vc_files(dir, &PathBuf::from(windows).join("System32"))
}

#[test]
fn windows_model_dependencies_can_be_local_or_system_wide() {
    let root = tempfile::tempdir().unwrap();
    let system = root.path().join("system");
    std::fs::create_dir(&system).unwrap();
    assert!(missing_vc_files(root.path(), &system));
    for file in ["msvcp140.dll", "vcruntime140.dll"] {
        std::fs::write(system.join(file), []).unwrap();
    }
    assert!(missing_vc_files(root.path(), &system));
    std::fs::write(root.path().join("vcruntime140_1.dll"), []).unwrap();
    assert!(!missing_vc_files(root.path(), &system));
}

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlmStatus {
    pub running: bool,
    pub loading: bool,
    pub custom: bool,
    pub model_sha256: Option<String>,
    pub model_bytes: Option<u64>,
    #[serde(default)]
    pub release: ReleaseState,
    pub model_alias: String,
    pub port: u16,
    pub endpoint: String,
    pub model_path: Option<String>,
    pub model_tier: String, // "Scout 1.0" | "Scout 1.0 Lite" | "Scout Custom" | "Scout 1.0"
    pub model_present: bool,
    pub llama_server_present: bool,
    #[serde(default)]
    pub needs_vc_runtime: bool,
    pub rdr2_running: bool,
    pub execution_mode: String, // "gpu" | "cpu_rdr2_guard" | "standby"
}

pub struct SlmManager {
    runtime: Mutex<Runtime>,
    installing: AtomicBool,
    install_cancel: AtomicBool,
}

impl Default for SlmManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SlmManager {
    pub fn new() -> Self {
        Self {
            runtime: Mutex::new(Runtime::default()),
            installing: AtomicBool::new(false),
            install_cancel: AtomicBool::new(false),
        }
    }

    /// Download whichever of the runtime and the model file is missing. One install at a
    /// time; `cancel_install` stops it and keeps the partial download for next time.
    pub fn install_local(
        &self,
        action: InstallAction,
        on_progress: &dyn Fn(install::InstallProgress),
    ) -> Result<SlmStatus> {
        {
            // Select and start both take this same lock before committing.
            let mut runtime = self.runtime.lock().unwrap();
            runtime.stopped()?;
            if runtime.selection.is_some() {
                bail!("Choose the installed model before downloading replacements.");
            }
            if self.installing.swap(true, Ordering::SeqCst) {
                bail!("An install is already running.");
            }
            runtime.generation = runtime.generation.wrapping_add(1);
            self.install_cancel.store(false, Ordering::SeqCst);
        }
        let result = (|| -> Result<()> {
            if action != InstallAction::Previous && self.find_llama_server().is_none() {
                install::install_runtime(&self.install_cancel, on_progress)?;
            }
            Self::library().switch(action, &self.install_cancel, on_progress)
        })();
        self.installing.store(false, Ordering::SeqCst);
        result.map(|_| self.status())
    }

    pub fn cancel_install(&self) {
        self.install_cancel.store(true, Ordering::SeqCst);
    }

    pub fn detect_rdr2_or_redm_running() -> bool {
        #[cfg(target_os = "windows")]
        {
            let mut cmd = Command::new("tasklist");
            cmd.args(["/NH", "/FO", "CSV"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            if let Ok(out) = cmd.output() {
                let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
                return text.contains("rdr2.exe")
                    || text.contains("redm.exe")
                    || text.contains("redm_b")
                    || text.contains("fivem.exe");
            }
        }
        false
    }

    pub fn find_model_path(&self) -> Option<PathBuf> {
        let runtime = self.runtime.lock().unwrap();
        if let Some(chosen) = runtime.selection.as_ref() {
            return chosen.path.is_file().then(|| chosen.path.clone());
        }
        Self::installed_model_path()
    }

    fn installed_model_path() -> Option<PathBuf> {
        Self::library()
            .selected()
            .ok()
            .flatten()
            .filter(|path| path.is_file())
    }

    fn library() -> Library {
        // Scout built-in model discovery order: Scout 1.0 -> Scout 1.0 Lite -> legacy fallbacks
        let filenames = [
            "scout-1-q4_k_m.gguf",
            "scout-1-lite-q4_k_m.gguf",
            "scout-redm-4b-q4_k_m.gguf",
            "scout-redm-2b-q4_k_m.gguf",
            "scout-redm-1.5b-q4_k_m.gguf",
        ];
        let mut candidates = Vec::new();
        for fname in filenames {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    candidates.push(dir.join("binaries").join(fname));
                    candidates.push(dir.join("resources").join(fname));
                }
            }
            candidates.push(install::models_dir().join(fname));
            #[cfg(debug_assertions)]
            candidates.push(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("binaries")
                    .join(fname),
            );
        }
        Library::new(candidates.into_iter().find(|p| p.is_file()))
    }

    pub fn find_llama_server(&self) -> Option<PathBuf> {
        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("binaries").join("llama-server.exe"));
                candidates.push(dir.join("llama-server.exe"));
            }
        }
        let dir = install::bin_dir();
        candidates.push(dir.join(install::RUNTIME_DIR).join("llama-server.exe"));
        candidates.push(dir.join("llama-server.exe"));
        #[cfg(debug_assertions)]
        {
            // A disposable desktop test may use the existing runtime read-only.
            if let Some(data) = dirs::data_local_dir() {
                let bin = data.join("scout-ide").join("bin");
                candidates.push(bin.join(install::RUNTIME_DIR).join("llama-server.exe"));
                candidates.push(bin.join("llama-server.exe"));
            }
            candidates
                .push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/llama-server.exe"));
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    fn detect_tier(model: &Option<PathBuf>) -> String {
        let Some(p) = model else {
            return "Scout 1.0".into();
        };
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if name.contains("lite") || name.contains("2b") {
            "Scout 1.0 Lite".into()
        } else if name.contains("scout-1") || name.contains("4b") {
            "Scout 1.0".into()
        } else {
            "Scout Custom".into()
        }
    }

    /// A file check is a point-in-time measurement. It never switches the
    /// active model, starts inference or adds a hash to periodic status polls.
    pub fn inspect_installed_model(&self) -> Result<SlmStatus> {
        let path = Self::installed_model_path().context("Install a local model first.")?;
        let checked = self.inspect_installed_at(&path)?;
        let mut status = self.status();
        if status.custom || status.model_path.as_deref() != path.to_str() {
            bail!("The active file changed. Check it again.");
        }
        status.model_sha256 = Some(checked.sha256);
        status.model_bytes = Some(checked.bytes);
        Ok(status)
    }

    fn inspect_installed_at(&self, path: &std::path::Path) -> Result<Selection> {
        let generation = {
            let mut runtime = self.runtime.lock().unwrap();
            if self.installing.load(Ordering::SeqCst) || runtime.selection.is_some() {
                bail!("Choose the installed model and finish installation first.");
            }
            runtime.begin(false)?
        };
        let result = std::path::absolute(path)
            .map_err(anyhow::Error::from)
            .and_then(|path| {
                Selection::inspect_with(path, |done, total| self.advance(generation, done, total))
            });
        self.runtime.lock().unwrap().finish_check(generation)?;
        result
    }

    /// The selection is session-local. An unavailable custom model is never
    /// replaced by a different file without the user's knowledge.
    pub fn select_model(&self, path: Option<String>) -> Result<SlmStatus> {
        let generation = {
            let mut runtime = self.runtime.lock().unwrap();
            if self.installing.load(Ordering::SeqCst) {
                bail!("Wait for the installation to finish first.");
            }
            runtime.begin(false)?
        };
        let choice = path
            .map(|p| {
                Selection::inspect_with(p.into(), |done, total| {
                    self.advance(generation, done, total)
                })
            })
            .transpose();
        self.runtime.lock().unwrap().select(generation, choice)?;
        Ok(self.status())
    }
    fn advance(&self, generation: u64, done: u64, total: u64) -> Result<()> {
        self.runtime
            .lock()
            .unwrap()
            .advance(generation, done, total)
    }

    pub fn progress(&self) -> Option<LocalProgress> {
        self.runtime.lock().unwrap().progress
    }

    pub fn cancel_operation(&self, generation: u64) -> bool {
        self.runtime.lock().unwrap().cancel(generation)
    }

    pub fn status(&self) -> SlmStatus {
        let rdr2 = Self::detect_rdr2_or_redm_running();
        let mut runtime = self.runtime.lock().unwrap();
        runtime.refresh();
        let selection = runtime.selection.as_ref();
        let measured = runtime.launched.as_ref().or(selection);
        let model = measured
            .map(|v| v.path.clone())
            .or_else(Self::installed_model_path);
        let tier = if selection.is_some() {
            "Scout Custom".to_owned()
        } else {
            Self::detect_tier(&model)
        };
        let alias = if tier == "Scout 1.0 Lite" {
            "scout-1-lite"
        } else {
            "scout-1"
        };
        let server = self.find_llama_server();
        SlmStatus {
            running: runtime.child.is_some() && !runtime.loading,
            loading: runtime.loading,
            custom: selection.is_some(),
            release: Self::library().state(),
            model_sha256: measured.map(|v| v.sha256.clone()),
            model_bytes: measured.map(|v| v.bytes),
            model_alias: alias.to_string(),
            port: SLM_PORT,
            endpoint: local_api(),
            model_tier: tier,
            model_path: model.as_ref().map(|p| p.to_string_lossy().to_string()),
            model_present: model.is_some_and(|p| p.is_file()),
            llama_server_present: server.is_some(),
            needs_vc_runtime: needs_vc_runtime(server.as_deref()),
            rdr2_running: rdr2,
            // Report the settings that actually launched this process. Opening
            // the game later cannot change llama-server's offload flags.
            execution_mode: runtime.mode.unwrap_or("standby").to_string(),
        }
    }

    pub fn start_local_slm(&self, model_override: Option<String>) -> Result<SlmStatus> {
        if model_override.is_some() {
            self.select_model(model_override)?;
        }
        let mut runtime = self.runtime.lock().unwrap();
        runtime.refresh();
        if runtime.loading {
            bail!("The local model is still starting.");
        }
        if runtime.child.is_some() {
            drop(runtime);
            return Ok(self.status());
        }
        if self.installing.load(Ordering::SeqCst) {
            bail!("Wait for the installation to finish first.");
        }
        let generation = runtime.begin(true)?;
        let chosen = runtime.selection.clone();
        drop(runtime);
        let result = self.launch(generation, chosen.as_ref());
        let mut runtime = self.runtime.lock().unwrap();
        runtime.check_launch(generation)?;
        if let Err(error) = result {
            runtime.stop();
            return Err(error);
        }
        runtime.loading = false;
        runtime.progress = None;
        drop(runtime);
        let status = self.status();
        if !status.running {
            bail!("The local model stopped while starting.");
        }
        Ok(status)
    }

    fn launch(&self, generation: u64, chosen: Option<&Selection>) -> Result<()> {
        let bin = self.find_llama_server().context("The runtime for the built-in model is not installed yet. Open Settings, then Models, and press Install.")?;
        if bin.parent() == Some(install::bin_dir().join(install::RUNTIME_DIR).as_path())
            && needs_vc_runtime(Some(&bin))
        {
            bail!("{VC_HELP}");
        }
        let verified = if let Some(choice) = chosen {
            choice.recheck(|done, total| self.advance(generation, done, total))?;
            choice.clone()
        } else {
            Self::library().for_launch(|done, total| self.advance(generation, done, total))?
        };
        let model = &verified.path;
        let rdr2 = Self::detect_rdr2_or_redm_running();
        let ngl = if rdr2 { "0" } else { "99" };
        let alias =
            if chosen.is_none() && Self::detect_tier(&Some(model.clone())) == "Scout 1.0 Lite" {
                "scout-1-lite"
            } else {
                "scout-1"
            };
        // A custom model authorizes exactly the selected file. Do not load a
        // neighboring projection file as a side effect.
        let mmproj = model
            .parent()
            .map(|dir| dir.join(format!("{}-mmproj-f16.gguf", alias)))
            .filter(|p| chosen.is_none() && !rdr2 && p.is_file());

        let key = session_key()?;
        let mut cmd = Command::new(&bin);
        // Inherited llama settings can append other keys or enable extra endpoints.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().to_ascii_uppercase().starts_with("LLAMA_") {
                cmd.env_remove(name);
            }
        }
        cmd.env("LLAMA_API_KEY", &key);
        cmd.args([
            "-m",
            &model.to_string_lossy(),
            "--alias",
            alias,
            "--host",
            "127.0.0.1",
            "--port",
            &SLM_PORT.to_string(),
            "--no-webui",
            "--no-slots",
            "--cors-origins",
            "localhost",
            "--no-cors-credentials",
            "--cors-methods",
            "GET,POST",
            "--cors-headers",
            "Authorization,Content-Type",
            "--parallel",
            "1",
            "--jinja",
            "--reasoning-format",
            "deepseek",
            "--cache-reuse",
            "256",
            "-fa",
            "on",
            "-ctk",
            "q8_0",
            "-ctv",
            "q8_0",
            "-ngl",
            ngl,
            "-c",
            "32768",
            "-t",
            "6",
        ]);
        if let Some(mm) = mmproj {
            cmd.args(["--mmproj", &mm.to_string_lossy()]);
        }
        let mut runtime = self.runtime.lock().unwrap();
        runtime.check_launch(generation)?;
        // Check ownership before opening the log. Do not replace another session's evidence.
        std::net::TcpListener::bind(("127.0.0.1", SLM_PORT)).context(
            "Scout's local model port is in use. Stop the other local runtime before retrying.",
        )?;
        // Keep what the runtime says about itself, so a failed start can be explained.
        let log_path = Self::log_path();
        let log_file = log_path.parent().and_then(|dir| {
            let _ = std::fs::create_dir_all(dir);
            std::fs::File::create(&log_path).ok()
        });
        cmd.stdout(Stdio::null());
        match log_file {
            Some(file) => cmd.stderr(Stdio::from(file)),
            None => cmd.stderr(Stdio::null()),
        };
        #[cfg(target_os = "windows")]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let child = cmd.spawn().with_context(|| {
            format!(
                "Could not start the built-in model's runtime at {}",
                bin.display()
            )
        })?;
        crate::procguard::tie_to_app_lifetime(&child);

        runtime.child = Some(child);
        runtime.key = Some(key.clone());
        runtime.launched = Some(verified);
        runtime.mode = Some(if rdr2 { "cpu_rdr2_guard" } else { "gpu" });
        drop(runtime);
        self.wait_until_ready(generation, alias, &key)
    }

    fn log_path() -> PathBuf {
        crate::app_data_root().join("llama-server.log")
    }

    /// An open port or a live child alone does not mean a model can answer.
    fn wait_until_ready(&self, generation: u64, alias: &str, key: &str) -> Result<()> {
        let client = ureq::AgentBuilder::new().redirects(0).build();
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        let endpoint = format!("http://127.0.0.1:{SLM_PORT}");
        loop {
            {
                let mut runtime = self.runtime.lock().unwrap();
                runtime.check_launch(generation)?;
                let child = runtime.child.as_mut().context("Local model stopped.")?;
                if let Some(status) = child.try_wait()? {
                    if cfg!(windows) && matches!(status.code().map(|n| n as u32), Some(0xc0000135 | 0xc0000139)) {
                        bail!("Windows could not load a library for the model. {VC_HELP} If that doesn't help, report Windows error {status}.");
                    }
                    bail!("{}", Self::explain_failed_start());
                }
            }
            if client.get(&format!("{endpoint}/health"))
                .timeout(Duration::from_millis(900))
                .call()
                .is_ok_and(|r| r.status() == 200)
            {
                // Never advertise a legacy or misconfigured server as ready.
                let models = format!("{endpoint}/v1/models");
                let denied = client.get(&models).timeout(Duration::from_secs(2)).call();
                let preflight = client.request("OPTIONS", &format!("{endpoint}/v1/chat/completions"))
                    .timeout(Duration::from_secs(2))
                    .set("Origin", "https://example.invalid")
                    .set("Access-Control-Request-Method", "POST")
                    .set("Access-Control-Request-Headers", "authorization,content-type")
                    .call();
                if !matches!(denied, Err(ureq::Error::Status(401, _)))
                    || !preflight.is_ok_and(|r| r.header("Access-Control-Allow-Origin").is_none())
                {
                    bail!("The local model failed its access checks. Reinstall the runtime in Settings, then Models.");
                }
                let matches = client.get(&models)
                    .set("Authorization", &format!("Bearer {key}"))
                    .timeout(Duration::from_secs(2))
                    .call()
                    .ok()
                    .and_then(|r| r.into_json::<serde_json::Value>().ok())
                    .is_some_and(|info| {
                        info["data"]
                            .as_array()
                            .is_some_and(|items| items.iter().any(|m| m["id"] == alias))
                    });
                if matches {
                    return Ok(());
                }
            }
            if std::time::Instant::now() >= deadline {
                bail!("The local model did not report ready within two minutes. Check the runtime log and available memory.")
            }
            std::thread::sleep(Duration::from_millis(350));
        }
    }

    /// Turn the runtime's last words into something a person can act on.
    fn explain_failed_start() -> String {
        let log_path = Self::log_path();
        let log = std::fs::read(&log_path)
            .map(|bytes| String::from_utf8_lossy(&bytes).to_string())
            .unwrap_or_default();
        format!(
            "The built-in model could not start. {} The full details are in {}.",
            Self::reason_from_log(&log),
            log_path.display()
        )
    }

    fn reason_from_log(log: &str) -> String {
        let lower = log.to_ascii_lowercase();
        let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
        if has(&[
            "out of memory",
            "outofdevicememory",
            "failed to allocate",
            "unable to allocate",
            "bad_alloc",
        ]) {
            "There was not enough free memory to load it. Close the game or other heavy programs, or use the smaller model, then try again.".into()
        } else if has(&[
            "couldn't bind",
            "could not bind",
            "address already in use",
            "bind failed",
            "failed to bind",
        ]) {
            format!(
                "Port {} is already in use, usually by a copy of the model that is still running. Restart Scout IDE, or end llama-server in Task Manager, then try again.",
                SLM_PORT
            )
        } else if has(&[
            "unknown argument",
            "invalid argument",
            "unrecognized option",
            "error: unknown",
        ]) {
            "The installed runtime does not accept one of the settings Scout IDE uses. Open Settings, then Models, and install it again.".into()
        } else if has(&[
            "failed to load model",
            "error loading model",
            "invalid magic",
            "failed to read",
        ]) {
            "The model file could not be read. It may be incomplete. Open Settings, then Models, and install it again.".into()
        } else {
            match log.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
                Some(last) => format!(
                    "It stopped with: {}",
                    last.chars().take(240).collect::<String>()
                ),
                None => "It stopped right away without saying why.".into(),
            }
        }
    }

    pub fn stop_local_slm(&self) -> SlmStatus {
        self.runtime.lock().unwrap().stop();
        self.status()
    }

    pub(crate) fn session_key(&self) -> Result<String> {
        let mut runtime = self.runtime.lock().unwrap();
        runtime.refresh();
        if runtime.loading || runtime.child.is_none() {
            bail!("Start the built-in model in Settings, then Models.");
        }
        runtime.key.clone().context("Local model authentication unavailable.")
    }

    /// Ultra-fast inline completion / Next-Edit ghost text against Built-in Scout RedM SLM (`enable_thinking: false`).
    pub fn fim_complete(
        &self,
        model: &str,
        prefix: &str,
        suffix: &str,
        file_path: &str,
    ) -> Result<String> {
        let url = format!("{}/chat/completions", local_api());
        let tail_prefix: String = prefix
            .chars()
            .rev()
            .take(1400)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let head_suffix: String = suffix.chars().take(500).collect();

        let body = json!({
            "model": model,
            "temperature": 0.1,
            "max_tokens": 72,
            "chat_template_kwargs": { "enable_thinking": false },
            "messages": [
                {
                    "role": "system",
                    "content": "You are Scout-RedM, an inline RedM/Cfx.re Lua 5.4 autocomplete engine. Output ONLY the exact code completion to insert at <CURSOR>. No markdown fences, no commentary."
                },
                {
                    "role": "user",
                    "content": format!("File: {}\n{}<CURSOR>{}", file_path, tail_prefix, head_suffix)
                }
            ]
        });

        let resp = ureq::AgentBuilder::new().redirects(0).build().post(&url)
            .timeout(Duration::from_secs(5))
            .set("Content-Type", "application/json")
            .set("Authorization", &format!("Bearer {}", self.session_key()?))
            .send_json(body)
            .with_context(|| format!("FIM request to {} failed", url))?;

        let val: serde_json::Value = resp.into_json()?;
        let text = val
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_start_matches("```lua")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .to_string();
        Ok(text)
    }
}
