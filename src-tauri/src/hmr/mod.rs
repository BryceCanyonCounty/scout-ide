pub mod simulator;

use anyhow::{Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const SCOUT_HMR_MANIFEST: &str = include_str!("../../../packages/scout-hmr/fxmanifest.lua");
const SCOUT_HMR_SERVER: &str = include_str!("../../../packages/scout-hmr/server/main.lua");
const SCOUT_HMR_CLIENT: &str = include_str!("../../../packages/scout-hmr/client/main.lua");

pub const HMR_BRIDGE_PORT: u16 = 47321;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HmrJob {
    pub id: u64,
    pub kind: String, // "reload_resource" | "hot_patch"
    pub resource: String,
    pub file: Option<String>,
    pub code: Option<String>,
    pub dependents: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HmrLogLine {
    pub timestamp: String,
    pub source: String, // "fxserver" | "scout-hmr" | "client" | "server" | "ide"
    pub level: String,  // "info" | "hmr" | "warn" | "error"
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HmrStatus {
    pub bridge_port: u16,
    pub bridge_running: bool,
    pub companion_connected: bool,
    pub fxserver_running: bool,
    pub fxserver_pid: Option<u32>,
    pub queued_jobs: usize,
    pub last_poll_age_secs: Option<u64>,
}

struct FxProcess {
    child: Child,
    stdin: Option<ChildStdin>,
}

pub struct HmrManager {
    jobs: Arc<Mutex<VecDeque<HmrJob>>>,
    logs: Arc<Mutex<VecDeque<HmrLogLine>>>,
    next_job_id: Arc<Mutex<u64>>,
    last_poll_epoch: Arc<Mutex<Option<u64>>>,
    bridge_running: Arc<Mutex<bool>>,
    fx_proc: Arc<Mutex<Option<FxProcess>>>,
}

impl HmrManager {
    pub fn new() -> Self {
        let mgr = Self {
            jobs: Arc::new(Mutex::new(VecDeque::new())),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(400))),
            next_job_id: Arc::new(Mutex::new(1)),
            last_poll_epoch: Arc::new(Mutex::new(None)),
            bridge_running: Arc::new(Mutex::new(false)),
            fx_proc: Arc::new(Mutex::new(None)),
        };
        mgr.start_bridge_server();
        mgr
    }

    pub fn push_log(&self, source: &str, level: &str, message: impl Into<String>) {
        push_log_shared(&self.logs, source, level, message.into());
    }

    fn start_bridge_server(&self) {
        let jobs = self.jobs.clone();
        let logs = self.logs.clone();
        let last_poll = self.last_poll_epoch.clone();
        let running = self.bridge_running.clone();

        thread::spawn(move || {
            let addr = format!("127.0.0.1:{}", HMR_BRIDGE_PORT);
            let server = match tiny_http::Server::http(&addr) {
                Ok(s) => s,
                Err(err) => {
                    push_log_shared(
                        &logs,
                        "ide",
                        "warn",
                        format!("HMR bridge could not bind {}: {}", addr, err),
                    );
                    return;
                }
            };

            *running.lock().unwrap() = true;
            push_log_shared(
                &logs,
                "ide",
                "info",
                format!("Scout HMR Bridge listening on http://{}", addr),
            );

            for mut req in server.incoming_requests() {
                let url = req.url().to_string();
                let method = req.method().as_str().to_string();

                if method == "GET" && url.starts_with("/health") {
                    let body = serde_json::json!({ "ok": true, "service": "scout-hmr-bridge" }).to_string();
                    let _ = req.respond(
                        tiny_http::Response::from_string(body)
                            .with_header(json_content_type()),
                    );
                } else if method == "GET" && url.starts_with("/poll") {
                    *last_poll.lock().unwrap() = Some(now_epoch());
                    let drained: Vec<HmrJob> = {
                        let mut q = jobs.lock().unwrap();
                        q.drain(..).collect()
                    };
                    let body = serde_json::json!({ "jobs": drained }).to_string();
                    let _ = req.respond(
                        tiny_http::Response::from_string(body)
                            .with_header(json_content_type()),
                    );
                } else if method == "POST" && url.starts_with("/telemetry") {
                    *last_poll.lock().unwrap() = Some(now_epoch());
                    let mut raw = String::new();
                    let _ = req.as_reader().read_to_string(&mut raw);
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let level = v.get("level").and_then(|x| x.as_str()).unwrap_or("info");
                        let src = v.get("source").and_then(|x| x.as_str()).unwrap_or("scout-hmr");
                        let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or(&raw);
                        push_log_shared(&logs, src, level, msg.to_string());
                    }
                    let _ = req.respond(
                        tiny_http::Response::from_string(r#"{"ok":true}"#)
                            .with_header(json_content_type()),
                    );
                } else {
                    let _ = req.respond(
                        tiny_http::Response::from_string(r#"{"error":"not_found"}"#)
                            .with_status_code(404)
                            .with_header(json_content_type()),
                    );
                }
            }
        });
    }

    pub fn status(&self) -> HmrStatus {
        let last = *self.last_poll_epoch.lock().unwrap();
        let age = last.map(|t| now_epoch().saturating_sub(t));
        let companion_connected = age.map(|a| a <= 4).unwrap_or(false);

        let mut fx_guard = self.fx_proc.lock().unwrap();
        let (fx_running, fx_pid) = if let Some(ref mut proc_state) = *fx_guard {
            match proc_state.child.try_wait() {
                Ok(None) => (true, Some(proc_state.child.id())),
                _ => {
                    *fx_guard = None;
                    (false, None)
                }
            }
        } else {
            (false, None)
        };

        HmrStatus {
            bridge_port: HMR_BRIDGE_PORT,
            bridge_running: *self.bridge_running.lock().unwrap(),
            companion_connected,
            fxserver_running: fx_running,
            fxserver_pid: fx_pid,
            queued_jobs: self.jobs.lock().unwrap().len(),
            last_poll_age_secs: age,
        }
    }

    pub fn recent_logs(&self) -> Vec<HmrLogLine> {
        self.logs.lock().unwrap().iter().cloned().collect()
    }

    pub fn clear_logs(&self) {
        self.logs.lock().unwrap().clear();
    }

    pub fn queue_reload(&self, resource: String, dependents: Vec<String>) -> HmrJob {
        let mut id_guard = self.next_job_id.lock().unwrap();
        let id = *id_guard;
        *id_guard += 1;
        drop(id_guard);

        let job = HmrJob {
            id,
            kind: "reload_resource".into(),
            resource: resource.clone(),
            file: None,
            code: None,
            dependents: dependents.clone(),
        };

        if self.status().companion_connected {
            self.jobs.lock().unwrap().push_back(job.clone());
            self.push_log(
                "scout-hmr",
                "hmr",
                format!(
                    "Queued Tier 1 HMR reload for `{}` (+{} dependents, auto-cleanup + session replay)",
                    resource,
                    dependents.len()
                ),
            );
        } else if self.status().fxserver_running {
            let _ = self.send_fxserver_command(&format!("refresh\nensure {}", resource));
            self.push_log(
                "fxserver",
                "hmr",
                format!("Sent direct `refresh; ensure {}` to local FXServer", resource),
            );
        } else {
            self.jobs.lock().unwrap().push_back(job.clone());
            self.push_log(
                "ide",
                "warn",
                format!(
                    "Queued HMR reload for `{}` — start FXServer or install `scout-hmr` to apply live",
                    resource
                ),
            );
        }
        job
    }

    pub fn queue_hot_patch(&self, resource: String, file: String, code: String) -> HmrJob {
        let mut id_guard = self.next_job_id.lock().unwrap();
        let id = *id_guard;
        *id_guard += 1;
        drop(id_guard);

        let job = HmrJob {
            id,
            kind: "hot_patch".into(),
            resource: resource.clone(),
            file: Some(file.clone()),
            code: Some(code),
            dependents: Vec::new(),
        };
        self.jobs.lock().unwrap().push_back(job.clone());
        self.push_log(
            "scout-hmr",
            "hmr",
            format!("Tier 3 Lua Hot-Patch dispatched for `{}/{}` (zero restart!)", resource, file),
        );
        job
    }

    pub fn start_fxserver(&self, workspace_root: &Path, fxserver_bin: Option<&str>) -> Result<String> {
        if self.status().fxserver_running {
            return Ok("FXServer is already running.".into());
        }

        let server_cfg = find_server_cfg(workspace_root)
            .context("Could not find `server.cfg` in this workspace.")?;
        let data_dir = server_cfg
            .parent()
            .unwrap_or(workspace_root)
            .to_path_buf();

        let bin = fxserver_bin
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .or_else(|| find_fxserver_exe(workspace_root))
            .context("Could not locate `FXServer.exe`. Place server artifacts in your server folder or configure the FXServer path.")?;

        let mut cmd = Command::new(&bin);
        cmd.current_dir(&data_dir)
            .arg("+exec")
            .arg("server.cfg")
            .arg("+set")
            .arg("gamename")
            .arg("rdr3")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(target_os = "windows")]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .with_context(|| format!("Failed launching FXServer at {:?}", bin))?;

        let pid = child.id();
        let stdin = child.stdin.take();

        if let Some(stdout) = child.stdout.take() {
            let logs = self.logs.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    let level = classify_fx_log_level(&line);
                    push_log_shared(&logs, "fxserver", level, line);
                }
            });
        }

        if let Some(stderr) = child.stderr.take() {
            let logs = self.logs.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    push_log_shared(&logs, "fxserver", "error", line);
                }
            });
        }

        *self.fx_proc.lock().unwrap() = Some(FxProcess { child, stdin });
        self.push_log(
            "ide",
            "hmr",
            format!("Started FXServer (PID {}) from {}", pid, data_dir.display()),
        );
        Ok(format!("Started FXServer (PID {})", pid))
    }

    pub fn stop_fxserver(&self) -> Result<String> {
        let mut guard = self.fx_proc.lock().unwrap();
        if let Some(mut proc_state) = guard.take() {
            let _ = proc_state.child.kill();
            let _ = proc_state.child.wait();
            self.push_log("ide", "info", "Stopped local FXServer.");
            Ok("Stopped local FXServer.".into())
        } else {
            Ok("FXServer is not running.".into())
        }
    }
}

impl Drop for HmrManager {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.fx_proc.lock() {
            if let Some(mut proc_state) = guard.take() {
                let _ = proc_state.child.kill();
                let _ = proc_state.child.wait();
            }
        }
    }
}

impl HmrManager {

    pub fn send_fxserver_command(&self, cmd: &str) -> Result<()> {
        let mut guard = self.fx_proc.lock().unwrap();
        if let Some(ref mut proc_state) = *guard {
            if let Some(ref mut stdin) = proc_state.stdin {
                writeln!(stdin, "{}", cmd.trim())?;
                stdin.flush()?;
                self.push_log("ide", "info", format!("> {}", cmd.trim()));
                return Ok(());
            }
        }
        anyhow::bail!("FXServer is not running.")
    }

    /// 1-click installs `scout-hmr` companion resource into the opened RedM server workspace.
    pub fn install_companion(&self, workspace_root: &Path) -> Result<String> {
        let resources_dir = if workspace_root.join("resources").is_dir() {
            workspace_root.join("resources")
        } else {
            workspace_root.to_path_buf()
        };
        let target = resources_dir.join("[scout]").join("scout-hmr");
        fs::create_dir_all(target.join("server"))?;
        fs::create_dir_all(target.join("client"))?;

        fs::write(target.join("fxmanifest.lua"), SCOUT_HMR_MANIFEST)?;
        fs::write(target.join("server").join("main.lua"), SCOUT_HMR_SERVER)?;
        fs::write(target.join("client").join("main.lua"), SCOUT_HMR_CLIENT)?;

        self.push_log(
            "ide",
            "hmr",
            format!(
                "Installed `scout-hmr` at {}. Add `ensure scout-hmr` to server.cfg (dev only) for zero-relog HMR!",
                target.display()
            ),
        );

        Ok(format!("Installed scout-hmr at {}", target.display()))
    }
}

/// Resolve the resource name owning a file by walking upwards until `fxmanifest.lua` is found.
pub fn find_owning_resource(file_path: &Path) -> Option<String> {
    let mut cur = file_path.parent();
    while let Some(dir) = cur {
        if dir.join("fxmanifest.lua").is_file() || dir.join("__resource.lua").is_file() {
            return dir.file_name().map(|s| s.to_string_lossy().to_string());
        }
        cur = dir.parent();
    }
    None
}

fn find_server_cfg(root: &Path) -> Option<PathBuf> {
    let direct = root.join("server.cfg");
    if direct.is_file() {
        return Some(direct);
    }
    for sub in ["server-data", "txData", "data"] {
        let p = root.join(sub).join("server.cfg");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn find_fxserver_exe(root: &Path) -> Option<PathBuf> {
    let candidates = [
        root.join("FXServer.exe"),
        root.join("server").join("FXServer.exe"),
        root.join("artifacts").join("FXServer.exe"),
        root.parent()
            .map(|p| p.join("FXServer.exe"))
            .unwrap_or_default(),
        root.parent()
            .map(|p| p.join("server").join("FXServer.exe"))
            .unwrap_or_default(),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn classify_fx_log_level(line: &str) -> &'static str {
    let lower = line.to_ascii_lowercase();
    if lower.contains("error") || lower.contains("exception") || lower.contains("script error") {
        "error"
    } else if lower.contains("warn") || lower.contains("hitch") {
        "warn"
    } else if lower.contains("started resource") || lower.contains("scout hmr") {
        "hmr"
    } else {
        "info"
    }
}

fn push_log_shared(logs: &Arc<Mutex<VecDeque<HmrLogLine>>>, source: &str, level: &str, message: String) {
    let mut guard = logs.lock().unwrap();
    if guard.len() >= 400 {
        guard.pop_front();
    }
    guard.push_back(HmrLogLine {
        timestamp: Local::now().format("%H:%M:%S").to_string(),
        source: source.to_string(),
        level: level.to_string(),
        message,
    });
}

fn json_content_type() -> tiny_http::Header {
    tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap()
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
