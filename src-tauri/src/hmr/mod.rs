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

const JOB_KIND_RELOAD: &str = "reload_resource";
const JOB_KIND_HOT_PATCH: &str = "hot_patch";
/// Returned (never queued, never sent to FXServer) when a job is refused, e.g. an unsafe resource name.
const JOB_KIND_REJECTED: &str = "rejected";

/// Most jobs kept waiting for the companion's next `/poll`. Jobs are already coalesced to one per
/// resource, so this only matters when many different resources are saved while nothing is polling.
const MAX_PENDING_JOBS: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HmrJob {
    pub id: u64,
    pub kind: String, // "reload_resource" | "hot_patch" | "rejected"
    pub resource: String,
    pub file: Option<String>,
    pub code: Option<String>,
    pub dependents: Vec<String>,
    /// Plain-language reason, only present when `kind` is "rejected" (the job was not queued).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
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

impl Default for HmrManager {
    fn default() -> Self {
        Self::new()
    }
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
        // The name ends up in an FXServer console line (`ensure <name>`) and may come from an AI
        // model, so anything that is not a plain resource name is refused before it goes anywhere.
        if !is_valid_resource_name(&resource) {
            return self.reject_job(resource, None);
        }
        let (dependents, skipped): (Vec<String>, Vec<String>) = dependents
            .into_iter()
            .partition(|d| is_valid_resource_name(d));
        if !skipped.is_empty() {
            self.push_log(
                "ide",
                "warn",
                format!(
                    "Ignored {} dependent name(s) that are not valid resource names",
                    skipped.len()
                ),
            );
        }

        let job = HmrJob {
            id: self.next_id(),
            kind: JOB_KIND_RELOAD.into(),
            resource: resource.clone(),
            file: None,
            code: None,
            dependents: dependents.clone(),
            error: None,
        };

        let status = self.status();
        if status.companion_connected {
            self.enqueue(job.clone());
            self.push_log(
                "scout-hmr",
                "hmr",
                format!(
                    "Queued Tier 1 HMR reload for `{}` (+{} dependents, auto-cleanup + session replay)",
                    resource,
                    dependents.len()
                ),
            );
        } else if status.fxserver_running {
            let ensure = format!("ensure {}", resource);
            match self.send_fxserver_lines(&["refresh", &ensure]) {
                Ok(()) => self.push_log(
                    "fxserver",
                    "hmr",
                    format!("Sent direct `refresh; ensure {}` to local FXServer", resource),
                ),
                Err(err) => self.push_log(
                    "ide",
                    "warn",
                    format!("Could not send the reload of `{}` to FXServer: {}", resource, err),
                ),
            }
        } else {
            self.enqueue(job.clone());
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
        if !is_valid_resource_name(&resource) {
            return self.reject_job(resource, Some(file));
        }

        let job = HmrJob {
            id: self.next_id(),
            kind: JOB_KIND_HOT_PATCH.into(),
            resource: resource.clone(),
            file: Some(file.clone()),
            code: Some(code),
            dependents: Vec::new(),
            error: None,
        };
        if self.enqueue(job.clone()) == Enqueued::CoveredByPendingReload {
            self.push_log(
                "scout-hmr",
                "hmr",
                format!(
                    "Hot-patch for `{}/{}` not queued separately — a full reload of `{}` is already waiting and will pick up the saved file",
                    resource, file, resource
                ),
            );
        } else {
            self.push_log(
                "scout-hmr",
                "hmr",
                format!("Tier 3 Lua Hot-Patch dispatched for `{}/{}` (zero restart!)", resource, file),
            );
        }
        job
    }

    fn next_id(&self) -> u64 {
        let mut id_guard = self.next_job_id.lock().unwrap();
        let id = *id_guard;
        *id_guard += 1;
        id
    }

    /// Adds a job to the pending queue (see `enqueue_job` for the coalescing rules) and logs when
    /// the size cap pushed older jobs out.
    fn enqueue(&self, job: HmrJob) -> Enqueued {
        let (outcome, dropped) = enqueue_job(&mut self.jobs.lock().unwrap(), job);
        if dropped > 0 {
            self.push_log(
                "ide",
                "warn",
                format!(
                    "Too many reloads waiting ({} max) — dropped the {} oldest",
                    MAX_PENDING_JOBS, dropped
                ),
            );
        }
        outcome
    }

    /// Refuses a job: nothing is queued and nothing is sent to FXServer. The caller gets a job with
    /// `kind: "rejected"`, `id: 0` and the reason in `error`.
    fn reject_job(&self, resource: String, file: Option<String>) -> HmrJob {
        let reason = if resource.is_empty() {
            "No resource name was given, so nothing was reloaded.".to_string()
        } else {
            format!(
                "`{}` is not a valid resource name, so nothing was reloaded. Resource names can only contain letters, numbers, `_`, `-` and `.`.",
                printable_preview(&resource)
            )
        };
        self.push_log("ide", "error", reason.clone());
        HmrJob {
            id: 0,
            kind: JOB_KIND_REJECTED.into(),
            resource,
            file,
            code: None,
            dependents: Vec::new(),
            error: Some(reason),
        }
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

        // A path supplied by the caller is only ever used when it really is the server program:
        // this command must not become a way to start an arbitrary executable.
        let bin = fxserver_bin
            .map(PathBuf::from)
            .filter(|p| p.is_file() && is_fxserver_program(p))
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
        // End the server when the IDE ends, however it ends (crash and Task Manager included).
        crate::procguard::tie_to_app_lifetime(&child);

        let pid = child.id();
        let stdin = child.stdin.take();

        if let Some(stdout) = child.stdout.take() {
            let logs = self.logs.clone();
            thread::spawn(move || {
                for_each_lossy_line(BufReader::new(stdout), |line| {
                    let level = classify_fx_log_level(&line);
                    push_log_shared(&logs, "fxserver", level, line);
                });
            });
        }

        if let Some(stderr) = child.stderr.take() {
            let logs = self.logs.clone();
            thread::spawn(move || {
                for_each_lossy_line(BufReader::new(stderr), |line| {
                    push_log_shared(&logs, "fxserver", "error", line);
                });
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

    pub fn launch_redm(&self) -> Result<String> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(&local_app).join("RedM").join("RedM.exe"));
            candidates.push(PathBuf::from(&local_app).join("RedM").join("RedM.app").join("RedM.exe"));
        }
        candidates.push(PathBuf::from(r"C:\RedM\RedM.exe"));
        candidates.push(PathBuf::from(r"D:\RedM\RedM.exe"));

        let bin = candidates
            .into_iter()
            .find(|p| p.is_file())
            .context("Could not find RedM.exe in %LOCALAPPDATA%\\RedM. Install RedM or launch it manually.")?;

        Command::new(&bin)
            .spawn()
            .with_context(|| format!("Failed launching RedM at {:?}", bin))?;

        self.push_log(
            "ide",
            "hmr",
            format!("Launched RedM client ({}). Connect to 127.0.0.1:30120 in F8.", bin.display()),
        );
        Ok(format!("Launched RedM ({})", bin.display()))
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

    /// Sends ONE console command to FXServer. Only the first line of `cmd` is sent: everything from
    /// the first line break on is dropped, so a pasted or generated multi-line string cannot run
    /// extra commands.
    pub fn send_fxserver_command(&self, cmd: &str) -> Result<()> {
        self.send_fxserver_lines(&[cmd])
    }

    /// Writes each entry as its own console line (internal sequences such as `refresh` then
    /// `ensure <resource>`). Every entry is cut down to a single line first.
    fn send_fxserver_lines(&self, lines: &[&str]) -> Result<()> {
        let mut guard = self.fx_proc.lock().unwrap();
        if let Some(ref mut proc_state) = *guard {
            if let Some(ref mut stdin) = proc_state.stdin {
                write_console_lines(stdin, lines)?;
                for line in lines {
                    self.push_log("ide", "info", format!("> {}", single_console_line(line)));
                }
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

        let msg = if let Some(cfg_path) = find_server_cfg(workspace_root) {
            let cfg_name = cfg_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("server.cfg");
            let added = ensure_in_server_cfg(&cfg_path, "scout-hmr")?;
            let mut m = if added {
                format!("Installed `scout-hmr` and added `ensure scout-hmr` to {}.", cfg_name)
            } else {
                format!("Updated `scout-hmr` (already ensured in {}).", cfg_name)
            };
            if self.status().fxserver_running {
                let _ = self.send_fxserver_lines(&["refresh", "ensure scout-hmr"]);
                m.push_str(" Started it on the running server.");
            }
            self.push_log("ide", "hmr", m.clone());
            m
        } else {
            let m = format!(
                "Installed `scout-hmr` at {}. No server.cfg found here — add `ensure scout-hmr` to your server config.",
                target.display()
            );
            self.push_log("ide", "warn", m.clone());
            m
        };

        Ok(msg)
    }
}

/// Ensures `ensure <resource_name>` is present (uncommented) in a `server.cfg`.
/// Returns `Ok(true)` if the directive was appended, `Ok(false)` if already active.
fn ensure_in_server_cfg(cfg_path: &Path, resource_name: &str) -> Result<bool> {
    let raw = fs::read_to_string(cfg_path)
        .with_context(|| format!("Failed reading {}", cfg_path.display()))?;

    for line in raw.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let code_part = trimmed.split('#').next().unwrap_or("").trim();
        let mut parts = code_part.split_whitespace();
        if let (Some(cmd), Some(res)) = (parts.next(), parts.next()) {
            let clean_res = res.trim_matches('"').trim_matches('\'');
            if (cmd.eq_ignore_ascii_case("ensure") || cmd.eq_ignore_ascii_case("start"))
                && clean_res == resource_name
            {
                return Ok(false);
            }
        }
    }

    let nl = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut updated = raw;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push_str(nl);
    }
    updated.push_str(&format!(
        "{nl}# Scout IDE Live Reload helper (dev only){nl}ensure {resource_name}{nl}"
    ));
    fs::write(cfg_path, updated)
        .with_context(|| format!("Failed updating {}", cfg_path.display()))?;
    Ok(true)
}

/// A resource name that is safe to put in an FXServer console line: letters, digits, `_`, `-`, `.`.
/// No spaces, quotes, `;` or line breaks, so it can never turn into a second console command.
fn is_valid_resource_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Short, single-line version of untrusted text for log lines and error messages.
fn printable_preview(text: &str) -> String {
    const MAX_CHARS: usize = 48;
    let mut out: String = text
        .chars()
        .take(MAX_CHARS)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.chars().count() > MAX_CHARS {
        out.push_str("...");
    }
    out
}

/// The first line of a console command, without surrounding whitespace. Everything from the first
/// `\r` or `\n` on is dropped.
fn single_console_line(cmd: &str) -> &str {
    let trimmed = cmd.trim();
    let end = trimmed.find(['\r', '\n']).unwrap_or(trimmed.len());
    trimmed[..end].trim_end()
}

/// Writes each entry as exactly one line, then flushes.
fn write_console_lines<W: Write>(out: &mut W, lines: &[&str]) -> std::io::Result<()> {
    for line in lines {
        writeln!(out, "{}", single_console_line(line))?;
    }
    out.flush()
}

/// Calls `on_line` for every line of `reader`, without the trailing `\n` / `\r\n`. Bytes that are
/// not valid UTF-8 (FXServer prints some messages in the Windows code page) are replaced with the
/// Unicode replacement character instead of ending the stream. Stops at end of input or on a read
/// error.
fn for_each_lossy_line<R: BufRead>(mut reader: R, mut on_line: impl FnMut(String)) {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                if buf.last() == Some(&b'\n') {
                    buf.pop();
                    if buf.last() == Some(&b'\r') {
                        buf.pop();
                    }
                }
                on_line(String::from_utf8_lossy(&buf).into_owned());
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Enqueued {
    /// Nothing was waiting for this resource; the job was added.
    Added,
    /// The job took the place of older waiting work for the same resource.
    Replaced,
    /// A hot patch that was not added because a full reload of the same resource is already
    /// waiting (the reload re-reads every file, including the one just saved).
    CoveredByPendingReload,
}

/// Adds `job` to the pending queue, keeping the queue small:
/// - a full reload replaces every waiting job for the same resource (older reloads and hot
///   patches); dependents of a replaced reload are carried over so they still get restarted;
/// - a hot patch replaces a waiting hot patch of the same resource + file, and is dropped when a
///   full reload of that resource is already waiting;
/// - the queue never holds more than `MAX_PENDING_JOBS`; the oldest are dropped first.
///
/// Returns what happened and how many old jobs the size cap pushed out.
fn enqueue_job(queue: &mut VecDeque<HmrJob>, mut job: HmrJob) -> (Enqueued, usize) {
    let is_reload = job.kind == JOB_KIND_RELOAD;

    if !is_reload
        && queue
            .iter()
            .any(|old| old.resource == job.resource && old.kind == JOB_KIND_RELOAD)
    {
        return (Enqueued::CoveredByPendingReload, 0);
    }

    let mut replaced = false;
    let mut carried_dependents: Vec<String> = Vec::new();
    queue.retain(|old| {
        if old.resource != job.resource {
            return true;
        }
        let superseded = is_reload || (old.kind == job.kind && old.file == job.file);
        if superseded {
            replaced = true;
            if old.kind == JOB_KIND_RELOAD {
                carried_dependents.extend(old.dependents.iter().cloned());
            }
        }
        !superseded
    });
    for dep in carried_dependents {
        if !job.dependents.contains(&dep) {
            job.dependents.push(dep);
        }
    }

    queue.push_back(job);

    let mut dropped = 0;
    while queue.len() > MAX_PENDING_JOBS {
        queue.pop_front();
        dropped += 1;
    }

    let outcome = if replaced { Enqueued::Replaced } else { Enqueued::Added };
    (outcome, dropped)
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

/// True for a file named like the Cfx.re server program (`FXServer.exe` on Windows, `FXServer` elsewhere).
fn is_fxserver_program(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("FXServer.exe") || n.eq_ignore_ascii_case("FXServer"))
        .unwrap_or(false)
}

fn find_fxserver_exe(root: &Path) -> Option<PathBuf> {
    let parent = root.parent();
    let grandparent = parent.and_then(|p| p.parent());
    let candidates = [
        root.join("FXServer.exe"),
        root.join("cfx").join("FXServer.exe"),
        root.join("server").join("FXServer.exe"),
        root.join("artifacts").join("FXServer.exe"),
        parent.map(|p| p.join("FXServer.exe")).unwrap_or_default(),
        parent.map(|p| p.join("cfx").join("FXServer.exe")).unwrap_or_default(),
        parent.map(|p| p.join("server").join("FXServer.exe")).unwrap_or_default(),
        parent.map(|p| p.join("artifacts").join("FXServer.exe")).unwrap_or_default(),
        grandparent.map(|p| p.join("cfx").join("FXServer.exe")).unwrap_or_default(),
        grandparent.map(|p| p.join("FXServer.exe")).unwrap_or_default(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// A manager without the HTTP bridge thread, so tests never touch the real bridge port.
    fn test_manager() -> HmrManager {
        HmrManager {
            jobs: Arc::new(Mutex::new(VecDeque::new())),
            logs: Arc::new(Mutex::new(VecDeque::new())),
            next_job_id: Arc::new(Mutex::new(1)),
            last_poll_epoch: Arc::new(Mutex::new(None)),
            bridge_running: Arc::new(Mutex::new(false)),
            fx_proc: Arc::new(Mutex::new(None)),
        }
    }

    fn reload(id: u64, resource: &str, dependents: &[&str]) -> HmrJob {
        HmrJob {
            id,
            kind: JOB_KIND_RELOAD.into(),
            resource: resource.into(),
            file: None,
            code: None,
            dependents: dependents.iter().map(|d| d.to_string()).collect(),
            error: None,
        }
    }

    fn hot_patch(id: u64, resource: &str, file: &str) -> HmrJob {
        HmrJob {
            id,
            kind: JOB_KIND_HOT_PATCH.into(),
            resource: resource.into(),
            file: Some(file.into()),
            code: Some(format!("-- code {}", id)),
            dependents: Vec::new(),
            error: None,
        }
    }

    fn queued(mgr: &HmrManager) -> Vec<HmrJob> {
        mgr.jobs.lock().unwrap().iter().cloned().collect()
    }

    const INJECTION: &str = "x\nadd_principal identifier.license:abc group.admin";

    // ---------- A: resource names and console lines ----------

    #[test]
    fn resource_names_allow_only_letters_digits_underscore_dash_dot() {
        for ok in ["bcc-stables", "vorp_core", "feather.menu", "Res-1_2.3", "a"] {
            assert!(is_valid_resource_name(ok), "{ok:?} should be accepted");
        }
        for bad in [
            "",
            INJECTION,
            "x\r",
            "x\radd_principal a b",
            "two words",
            "a;quit",
            "a\"b",
            "[bcc]",
            "res/../other",
            "caf\u{e9}",
            "tab\there",
        ] {
            assert!(!is_valid_resource_name(bad), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn queue_reload_refuses_a_name_carrying_a_second_console_command() {
        let mgr = test_manager();
        let job = mgr.queue_reload(INJECTION.to_string(), Vec::new());

        assert_eq!(job.kind, "rejected");
        assert_eq!(job.id, 0);
        let reason = job.error.expect("a rejected job explains why");
        assert!(reason.contains("not a valid resource name"), "{reason}");
        assert!(!reason.contains('\n'), "the reason must stay on one line: {reason:?}");

        assert!(queued(&mgr).is_empty(), "nothing may be queued for the companion");
        assert_eq!(mgr.status().queued_jobs, 0);
        let logs = mgr.recent_logs();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].level, "error");
        assert!(!logs[0].message.contains('\n'));

        // A refused job does not use up a job id.
        assert_eq!(mgr.queue_reload("bcc-stables".into(), Vec::new()).id, 1);
    }

    #[test]
    fn queue_reload_refuses_an_empty_name() {
        let mgr = test_manager();
        let job = mgr.queue_reload(String::new(), Vec::new());
        assert_eq!(job.kind, "rejected");
        assert!(queued(&mgr).is_empty());
    }

    #[test]
    fn queue_hot_patch_refuses_an_unsafe_resource_name() {
        let mgr = test_manager();
        let job = mgr.queue_hot_patch(INJECTION.to_string(), "config.lua".into(), "Config = {}".into());
        assert_eq!(job.kind, "rejected");
        assert!(job.code.is_none());
        assert!(queued(&mgr).is_empty());
    }

    #[test]
    fn queue_reload_drops_unsafe_dependent_names_but_keeps_the_rest() {
        let mgr = test_manager();
        let job = mgr.queue_reload(
            "bcc-stables".into(),
            vec!["vorp_core".into(), "bad name\nquit".into(), "feather-menu".into()],
        );
        assert_eq!(job.kind, "reload_resource");
        assert_eq!(job.dependents, vec!["vorp_core", "feather-menu"]);
        assert_eq!(queued(&mgr)[0].dependents, vec!["vorp_core", "feather-menu"]);
    }

    #[test]
    fn accepted_jobs_serialize_exactly_as_before() {
        let mgr = test_manager();
        let job = mgr.queue_reload("bcc-stables".into(), vec!["vorp_core".into()]);
        let json = serde_json::to_value(&job).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "id": 1,
                "kind": "reload_resource",
                "resource": "bcc-stables",
                "file": null,
                "code": null,
                "dependents": ["vorp_core"],
            })
        );
    }

    #[test]
    fn single_console_line_keeps_only_the_first_line() {
        assert_eq!(single_console_line("status"), "status");
        assert_eq!(single_console_line("  ensure bcc-stables  "), "ensure bcc-stables");
        assert_eq!(single_console_line("say hi\nquit"), "say hi");
        assert_eq!(single_console_line("say hi\r\nquit"), "say hi");
        assert_eq!(single_console_line("say hi\rquit"), "say hi");
        assert_eq!(single_console_line("say hi  \n\nquit\nstop"), "say hi");
        assert_eq!(single_console_line("status\n"), "status");
        assert_eq!(single_console_line(""), "");
    }

    #[test]
    fn write_console_lines_writes_one_line_per_entry() {
        let mut out = Vec::new();
        write_console_lines(&mut out, &["refresh", "ensure bcc-stables"]).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "refresh\nensure bcc-stables\n");

        let mut out = Vec::new();
        write_console_lines(&mut out, &["say hi\nadd_principal identifier.license:abc group.admin"]).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "say hi\n");
    }

    /// Stand-in for FXServer: a child process that copies its stdin to its stdout.
    fn spawn_echo_process() -> Child {
        #[cfg(target_os = "windows")]
        let mut cmd = {
            let mut c = Command::new("findstr");
            c.arg("^");
            c
        };
        #[cfg(not(target_os = "windows"))]
        let mut cmd = Command::new("cat");
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("could not start the stdin-echo helper process")
    }

    /// Closes the stand-in's stdin and returns every line it received.
    fn finish_echo_process(mgr: &HmrManager) -> Vec<String> {
        let mut proc_state = mgr.fx_proc.lock().unwrap().take().expect("process was attached");
        drop(proc_state.stdin.take());
        let mut raw = Vec::new();
        proc_state
            .child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut raw)
            .unwrap();
        let _ = proc_state.child.wait();
        String::from_utf8_lossy(&raw).lines().map(str::to_string).collect()
    }

    #[test]
    fn only_safe_single_lines_reach_the_server_process_stdin() {
        let mgr = test_manager();
        let mut child = spawn_echo_process();
        let stdin = child.stdin.take();
        *mgr.fx_proc.lock().unwrap() = Some(FxProcess { child, stdin });
        assert!(mgr.status().fxserver_running);

        // Internal two-line sequence still works.
        let ok = mgr.queue_reload("bcc-stables".into(), Vec::new());
        assert_eq!(ok.kind, "reload_resource");
        // Injected resource name: refused, nothing written.
        let bad = mgr.queue_reload(INJECTION.to_string(), Vec::new());
        assert_eq!(bad.kind, "rejected");
        // User-typed command: first line only.
        mgr.send_fxserver_command("status\r\nadd_principal identifier.license:abc group.admin")
            .unwrap();

        assert!(queued(&mgr).is_empty(), "direct reloads are not queued");
        assert_eq!(
            finish_echo_process(&mgr),
            vec!["refresh", "ensure bcc-stables", "status"]
        );
    }

    #[test]
    fn send_fxserver_command_fails_plainly_when_no_server_is_running() {
        let mgr = test_manager();
        let err = mgr.send_fxserver_command("status").unwrap_err();
        assert_eq!(err.to_string(), "FXServer is not running.");
    }

    // ---------- B: console reader ----------

    #[test]
    fn only_the_server_program_is_accepted_as_a_custom_path() {
        assert!(is_fxserver_program(Path::new("C:/server/FXServer.exe")));
        assert!(is_fxserver_program(Path::new("/opt/fx/fxserver")));
        assert!(!is_fxserver_program(Path::new("C:/Windows/System32/cmd.exe")));
        assert!(!is_fxserver_program(Path::new("C:/server/FXServer.exe.bat")));
        assert!(!is_fxserver_program(Path::new("C:/server/")));
    }

    #[test]
    fn console_reader_survives_non_utf8_lines() {
        // 0xE0 / 0xE8 are CP1252 `à` / `è`: not valid UTF-8 on their own.
        let raw: &[u8] = b"first line\r\nd\xe9j\xe0 vu cr\xe8me\r\nafter the bad line\nlast without newline";
        let mut lines = Vec::new();
        for_each_lossy_line(BufReader::new(raw), |line| lines.push(line));

        assert_eq!(lines.len(), 4, "{lines:?}");
        assert_eq!(lines[0], "first line");
        assert_eq!(lines[1], "d\u{fffd}j\u{fffd} vu cr\u{fffd}me");
        assert_eq!(lines[2], "after the bad line");
        assert_eq!(lines[3], "last without newline");
    }

    #[test]
    fn console_reader_keeps_blank_lines_and_valid_utf8() {
        let raw = "a\r\n\r\ncaf\u{e9}\n".as_bytes();
        let mut lines = Vec::new();
        for_each_lossy_line(BufReader::new(raw), |line| lines.push(line));
        assert_eq!(lines, vec!["a", "", "caf\u{e9}"]);
    }

    // ---------- C: pending queue ----------

    #[test]
    fn repeated_reloads_of_one_resource_leave_one_pending_job() {
        let mut q = VecDeque::new();
        assert_eq!(enqueue_job(&mut q, reload(1, "bcc-stables", &[])), (Enqueued::Added, 0));
        for id in 2..=30 {
            assert_eq!(enqueue_job(&mut q, reload(id, "bcc-stables", &[])), (Enqueued::Replaced, 0));
        }
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].id, 30, "the newest job is the one kept");
    }

    #[test]
    fn different_resources_keep_their_own_job_in_order() {
        let mut q = VecDeque::new();
        enqueue_job(&mut q, reload(1, "a", &[]));
        enqueue_job(&mut q, reload(2, "b", &[]));
        enqueue_job(&mut q, reload(3, "a", &[]));
        let order: Vec<(u64, &str)> = q.iter().map(|j| (j.id, j.resource.as_str())).collect();
        assert_eq!(order, vec![(2, "b"), (3, "a")]);
    }

    #[test]
    fn a_full_reload_replaces_waiting_hot_patches() {
        let mut q = VecDeque::new();
        enqueue_job(&mut q, hot_patch(1, "a", "config.lua"));
        enqueue_job(&mut q, hot_patch(2, "b", "config.lua"));
        assert_eq!(enqueue_job(&mut q, reload(3, "a", &[])), (Enqueued::Replaced, 0));
        let kinds: Vec<(u64, &str)> = q.iter().map(|j| (j.id, j.kind.as_str())).collect();
        assert_eq!(kinds, vec![(2, "hot_patch"), (3, "reload_resource")]);
    }

    #[test]
    fn a_hot_patch_does_not_displace_a_waiting_full_reload() {
        let mut q = VecDeque::new();
        enqueue_job(&mut q, reload(1, "a", &["dep"]));
        assert_eq!(
            enqueue_job(&mut q, hot_patch(2, "a", "config.lua")),
            (Enqueued::CoveredByPendingReload, 0)
        );
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].id, 1);
        assert_eq!(q[0].kind, "reload_resource");
    }

    #[test]
    fn a_newer_hot_patch_replaces_the_older_one_for_the_same_file() {
        let mut q = VecDeque::new();
        enqueue_job(&mut q, hot_patch(1, "a", "config.lua"));
        assert_eq!(enqueue_job(&mut q, hot_patch(2, "a", "config.lua")), (Enqueued::Replaced, 0));
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].code.as_deref(), Some("-- code 2"));

        // A different file of the same resource is different work and is kept.
        assert_eq!(enqueue_job(&mut q, hot_patch(3, "a", "shared.lua")), (Enqueued::Added, 0));
        assert_eq!(q.len(), 2);
    }

    #[test]
    fn a_replacing_reload_keeps_the_dependents_of_the_one_it_replaces() {
        let mut q = VecDeque::new();
        enqueue_job(&mut q, reload(1, "core", &["shop", "stables"]));
        enqueue_job(&mut q, reload(2, "core", &["stables", "bank"]));
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].dependents, vec!["stables", "bank", "shop"]);
    }

    #[test]
    fn the_queue_is_capped_and_drops_the_oldest() {
        let mut q = VecDeque::new();
        let total = MAX_PENDING_JOBS as u64 + 5;
        let mut dropped = 0;
        for id in 1..=total {
            dropped += enqueue_job(&mut q, reload(id, &format!("res{}", id), &[])).1;
        }
        assert_eq!(dropped, 5);
        assert_eq!(q.len(), MAX_PENDING_JOBS);
        assert_eq!(q.front().unwrap().id, 6, "the five oldest were dropped");
        assert_eq!(q.back().unwrap().id, total);
    }

    #[test]
    fn saving_many_times_with_no_companion_queues_one_reload() {
        let mgr = test_manager();
        let mut last_id = 0;
        for _ in 0..40 {
            let job = mgr.queue_reload("bcc-stables".into(), Vec::new());
            // What the caller gets back is unchanged: a normal reload job with a fresh id.
            assert_eq!(job.kind, "reload_resource");
            assert!(job.id > last_id);
            last_id = job.id;
        }
        assert_eq!(mgr.status().queued_jobs, 1);
        assert_eq!(queued(&mgr)[0].id, last_id);
    }

    #[test]
    fn a_hot_patch_behind_a_waiting_reload_is_not_queued_twice() {
        let mgr = test_manager();
        mgr.queue_reload("bcc-stables".into(), Vec::new());
        let patch = mgr.queue_hot_patch("bcc-stables".into(), "config.lua".into(), "Config = {}".into());
        assert_eq!(patch.kind, "hot_patch", "the returned job is unchanged");
        let pending = queued(&mgr);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].kind, "reload_resource");
    }

    #[test]
    fn ensure_in_server_cfg_adds_entry_and_preserves_crlf() {
        let dir = std::env::temp_dir().join(format!("scout_cfg_add_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let cfg = dir.join("server.cfg");
        fs::write(&cfg, "sv_hostname \"Test\"\r\nensure chat\r\n").unwrap();

        let added = ensure_in_server_cfg(&cfg, "scout-hmr").unwrap();
        assert!(added);
        let body = fs::read_to_string(&cfg).unwrap();
        assert!(body.contains("\r\nensure scout-hmr\r\n"));
        assert!(!body.contains("\nensure scout-hmr\n"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_in_server_cfg_is_idempotent() {
        let dir = std::env::temp_dir().join(format!("scout_cfg_idem_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let cfg_ensure = dir.join("ensure.cfg");
        let original = "ensure chat\nensure scout-hmr\n";
        fs::write(&cfg_ensure, original).unwrap();
        assert!(!ensure_in_server_cfg(&cfg_ensure, "scout-hmr").unwrap());
        assert_eq!(fs::read_to_string(&cfg_ensure).unwrap(), original);

        let cfg_start = dir.join("start.cfg");
        fs::write(&cfg_start, "START \"scout-hmr\"\n").unwrap();
        assert!(!ensure_in_server_cfg(&cfg_start, "scout-hmr").unwrap());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_in_server_cfg_ignores_commented_line() {
        let dir = std::env::temp_dir().join(format!("scout_cfg_cmt_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let cfg = dir.join("server.cfg");
        fs::write(&cfg, "ensure chat\n# ensure scout-hmr\n").unwrap();

        let added = ensure_in_server_cfg(&cfg, "scout-hmr").unwrap();
        assert!(added);
        let body = fs::read_to_string(&cfg).unwrap();
        assert!(body.ends_with("\nensure scout-hmr\n"));

        let _ = fs::remove_dir_all(&dir);
    }
}
