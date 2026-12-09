pub mod install;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

pub const SLM_PORT: u16 = 47322;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlmStatus {
    pub running: bool,
    pub port: u16,
    pub endpoint: String,
    pub model_path: Option<String>,
    pub model_tier: String, // "Scout 1.0" | "Scout 1.0 Lite" | "Scout Custom" | "Scout 1.0"
    pub model_present: bool,
    pub llama_server_present: bool,
    pub rdr2_running: bool,
    pub execution_mode: String, // "gpu" | "cpu_rdr2_guard" | "standby"
}

pub struct SlmManager {
    proc: Arc<Mutex<Option<Child>>>,
    mode: Arc<Mutex<String>>,
    custom_model_path: Arc<Mutex<Option<PathBuf>>>,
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
            proc: Arc::new(Mutex::new(None)),
            mode: Arc::new(Mutex::new("standby".into())),
            custom_model_path: Arc::new(Mutex::new(None)),
            installing: AtomicBool::new(false),
            install_cancel: AtomicBool::new(false),
        }
    }

    /// Download whichever of the runtime and the model file is missing. One install at a
    /// time; `cancel_install` stops it and keeps the partial download for next time.
    pub fn install_missing(&self, on_progress: &dyn Fn(install::InstallProgress)) -> Result<SlmStatus> {
        if self.installing.swap(true, Ordering::SeqCst) {
            bail!("An install is already running.");
        }
        self.install_cancel.store(false, Ordering::SeqCst);
        let result = (|| -> Result<()> {
            if self.find_llama_server().is_none() {
                install::install_runtime(&self.install_cancel, on_progress)?;
            }
            if self.find_model_path().is_none() && !install::SCOUT_MODEL_REPO.is_empty() {
                install::install_model(&self.install_cancel, on_progress)?;
            }
            Ok(())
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
        if let Some(p) = self.custom_model_path.lock().unwrap().clone() {
            if p.is_file() {
                return Some(p);
            }
        }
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
            if let Some(data) = dirs::data_local_dir() {
                candidates.push(data.join("scout-ide").join("models").join(fname));
            }
            candidates.push(PathBuf::from("src-tauri/binaries").join(fname));
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    pub fn find_llama_server(&self) -> Option<PathBuf> {
        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("binaries").join("llama-server.exe"));
                candidates.push(dir.join("llama-server.exe"));
            }
        }
        if let Some(data) = dirs::data_local_dir() {
            candidates.push(data.join("scout-ide").join("bin").join("llama-server.exe"));
        }
        candidates.push(PathBuf::from("src-tauri/binaries/llama-server.exe"));
        candidates.push(PathBuf::from("llama-server.exe"));
        candidates.into_iter().find(|p| p.is_file())
    }

    fn detect_tier(model: &Option<PathBuf>) -> String {
        let Some(p) = model else {
            return "Scout 1.0".into();
        };
        let lower = p.to_string_lossy().to_ascii_lowercase();
        if lower.contains("lite") || lower.contains("2b") {
            "Scout 1.0 Lite".into()
        } else if lower.contains("scout-1") || lower.contains("4b") {
            "Scout 1.0".into()
        } else {
            "Scout Custom".into()
        }
    }

    pub fn status(&self) -> SlmStatus {
        let rdr2 = Self::detect_rdr2_or_redm_running();
        let mut guard = self.proc.lock().unwrap();
        let running = if let Some(ref mut ch) = *guard {
            match ch.try_wait() {
                Ok(None) => true,
                _ => {
                    *guard = None;
                    false
                }
            }
        } else {
            false
        };
        drop(guard);

        let model = self.find_model_path();
        let server_bin = self.find_llama_server();
        let mode = if !running {
            "standby".to_string()
        } else if rdr2 {
            "cpu_rdr2_guard".to_string()
        } else {
            self.mode.lock().unwrap().clone()
        };

        SlmStatus {
            running,
            port: SLM_PORT,
            endpoint: format!("http://127.0.0.1:{}/v1", SLM_PORT),
            model_tier: Self::detect_tier(&model),
            model_path: model.as_ref().map(|p| p.to_string_lossy().to_string()),
            model_present: model.is_some(),
            llama_server_present: server_bin.is_some(),
            rdr2_running: rdr2,
            execution_mode: mode,
        }
    }

    pub fn start_local_slm(&self, model_override: Option<String>) -> Result<SlmStatus> {
        if let Some(m) = model_override {
            let p = PathBuf::from(m);
            if p.is_file() {
                *self.custom_model_path.lock().unwrap() = Some(p);
            }
        }
        if self.status().running {
            return Ok(self.status());
        }

        let model = self
            .find_model_path()
            .context("The built-in model is not installed yet. Open Settings, then Models, and press Install.")?;
        let bin = self
            .find_llama_server()
            .context("The runtime for the built-in model is not installed yet. Open Settings, then Models, and press Install.")?;

        let rdr2 = Self::detect_rdr2_or_redm_running();
        // RDR2.exe / RedM.exe GPU Guard: offload to CPU threads while game is running to prevent VRAM OOM!
        let ngl = if rdr2 { "0" } else { "99" };

        // Kyber/Hilt-hardened llama-server runtime flags (build 13051+):
        //   --jinja                      -> Native Qwen3.5 / GBNF-constrained tool-calling grammar
        //   --reasoning-format deepseek  -> Clean separation of reasoning_content vs content
        //   --parallel 1                 -> Full single-slot 32K context without KV buffer splitting
        //   --cache-reuse 256            -> KV prefix cache reuse across multi-turn agent loops
        //   -fa on / -ctk q8_0 -ctv q8_0 -> Flash Attention + Q8_0 KV cache (2x context in half VRAM)
        //   --mmproj (auto if present)   -> Preserves native NUI screenshot vision when not in RDR2 CPU Guard
        let alias = if Self::detect_tier(&Some(model.clone())) == "Scout 1.0 Lite" {
            "scout-1-lite"
        } else {
            "scout-1"
        };
        let mmproj = model
            .parent()
            .map(|dir| dir.join(format!("{}-mmproj-f16.gguf", alias)))
            .filter(|p| !rdr2 && p.is_file());

        let mut cmd = Command::new(&bin);
        cmd.args([
            "-m",
            &model.to_string_lossy(),
            "--alias",
            alias,
            "--host",
            "127.0.0.1",
            "--port",
            &SLM_PORT.to_string(),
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
        let child = cmd
            .spawn()
            .with_context(|| format!("Could not start the built-in model's runtime at {}", bin.display()))?;
        crate::procguard::tie_to_app_lifetime(&child);

        *self.proc.lock().unwrap() = Some(child);
        *self.mode.lock().unwrap() = if rdr2 {
            "cpu_rdr2_guard".into()
        } else {
            "gpu".into()
        };
        self.wait_until_ready()?;
        Ok(self.status())
    }

    fn log_path() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("scout-ide")
            .join("llama-server.log")
    }

    /// Wait for the model to finish loading, so "running" means it can answer. Returns an
    /// error that says why when the runtime exits instead (not enough memory, port taken).
    /// Loading a large model on a slow disk can outlast the wait; that is not an error.
    fn wait_until_ready(&self) -> Result<()> {
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        let health = format!("http://127.0.0.1:{}/health", SLM_PORT);
        loop {
            {
                let mut guard = self.proc.lock().unwrap();
                match guard.as_mut() {
                    // Stopped by the user while it was loading.
                    None => return Ok(()),
                    Some(child) => {
                        if let Ok(Some(_)) = child.try_wait() {
                            *guard = None;
                            drop(guard);
                            *self.mode.lock().unwrap() = "standby".into();
                            bail!("{}", Self::explain_failed_start());
                        }
                    }
                }
            }
            let ready = ureq::get(&health)
                .timeout(Duration::from_millis(900))
                .call()
                .map(|r| r.status() == 200)
                .unwrap_or(false);
            if ready || std::time::Instant::now() >= deadline {
                return Ok(());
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
        if has(&["out of memory", "outofdevicememory", "failed to allocate", "unable to allocate", "bad_alloc"]) {
            "There was not enough free memory to load it. Close the game or other heavy programs, or use the smaller model, then try again.".into()
        } else if has(&["couldn't bind", "could not bind", "address already in use", "bind failed", "failed to bind"]) {
            format!(
                "Port {} is already in use, usually by a copy of the model that is still running. Restart Scout IDE, or end llama-server in Task Manager, then try again.",
                SLM_PORT
            )
        } else if has(&["unknown argument", "invalid argument", "unrecognized option", "error: unknown"]) {
            "The installed runtime does not accept one of the settings Scout IDE uses. Open Settings, then Models, and install it again.".into()
        } else if has(&["failed to load model", "error loading model", "invalid magic", "failed to read"]) {
            "The model file could not be read. It may be incomplete. Open Settings, then Models, and install it again.".into()
        } else {
            match log.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
                Some(last) => format!("It stopped with: {}", last.chars().take(240).collect::<String>()),
                None => "It stopped right away without saying why.".into(),
            }
        }
    }

    pub fn stop_local_slm(&self) -> SlmStatus {
        if let Some(mut ch) = self.proc.lock().unwrap().take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
        *self.mode.lock().unwrap() = "standby".into();
        self.status()
    }
}

impl Drop for SlmManager {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.proc.lock() {
            if let Some(mut ch) = guard.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
    }
}

impl SlmManager {

    /// Ultra-fast inline completion / Next-Edit ghost text against Built-in Scout RedM SLM (`enable_thinking: false`).
    pub fn fim_complete(
        &self,
        endpoint_base: &str,
        model: &str,
        api_key: Option<&str>,
        prefix: &str,
        suffix: &str,
        file_path: &str,
    ) -> Result<String> {
        let url = format!("{}/chat/completions", endpoint_base.trim_end_matches('/'));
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

        let mut http_req = ureq::post(&url)
            .timeout(Duration::from_secs(5))
            .set("Content-Type", "application/json");
        if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
            http_req = http_req.set("Authorization", &format!("Bearer {}", key.trim()));
        }

        let resp = http_req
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
