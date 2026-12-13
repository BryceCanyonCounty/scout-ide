#[cfg(all(test, windows))]
pub(crate) mod e2e;
pub mod game_log;
pub mod live;
pub mod simulator;
pub mod scenario;
pub mod trace;

use anyhow::{Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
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
const SCOUT_HMR_DEBUG: &str = include_str!("../../../packages/scout-hmr/server/debug.lua");
const SCOUT_HMR_CLIENT: &str = include_str!("../../../packages/scout-hmr/client/main.lua");

pub const HMR_BRIDGE_PORT: u16 = 47321;

const JOB_KIND_RELOAD: &str = "reload_resource";
/// Returned (never queued, never sent to FXServer) when a job is refused, e.g. an unsafe resource name.
const JOB_KIND_REJECTED: &str = "rejected";

/// The companion resource's own name: it cannot stop and restart itself from inside.
const COMPANION_RESOURCE: &str = "scout-hmr";

/// Most jobs kept waiting for the companion's next `/poll`. Jobs are already coalesced to one per
/// resource, so this only matters when many different resources are saved while nothing is polling.
const MAX_PENDING_JOBS: usize = 32;

/// Waiting jobs older than this are thrown away when the companion polls, so a server that boots
/// long after the saves does not restart a pile of scripts.
const JOB_MAX_AGE_SECS: u64 = 60;

/// Header the companion sends its per-install token in.
const TOKEN_HEADER: &str = "X-Scout-Token";
/// Convar (in `server.cfg`) the companion reads the token from.
const TOKEN_CONVAR: &str = "scout_hmr_token";
/// Lets Live Reload run `refresh` (re-read script manifests) before a restart. Without it the
/// server answers "Access denied for command refresh." and new files in a manifest are missed.
const REFRESH_ACE_LINE: &str = "add_ace resource.scout-hmr command.refresh allow";

/// What happened to a reload request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReloadOutcome {
    /// Handed to the running server (the companion picks it up within a second, or the reload was
    /// written straight to the server console).
    Delivered,
    /// No server is connected; the reload waits (up to `JOB_MAX_AGE_SECS`) for one to connect.
    #[default]
    Queued,
    /// The reload could not be sent; `error` says why.
    Failed,
    /// Too many reloads were already waiting, so this one was not kept.
    Dropped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HmrJob {
    pub id: u64,
    pub kind: String, // "reload_resource" | "rejected"
    pub resource: String,
    pub file: Option<String>,
    pub dependents: Vec<String>,
    /// Plain-language reason, present when `kind` is "rejected" or the outcome is failed/dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub outcome: ReloadOutcome,
    /// When the job was queued (epoch seconds); used to expire stale jobs. Not sent anywhere.
    #[serde(skip)]
    queued_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HmrLogLine {
    /// Rises by one with every line this app logs, so a reader can ask for "everything after N".
    #[serde(default)]
    pub seq: u64,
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
    /// A server is trying to connect without the right token: its Live Reload copy is out of date
    /// (or was set up by another Scout IDE install). Re-running the install fixes it.
    #[serde(default)]
    pub companion_needs_update: bool,
}

struct FxProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    /// The server.cfg it was started with, so RedM can be sent to the right port.
    server_cfg: Option<PathBuf>,
}

impl FxProcess {
    /// Give the server a chance to disconnect the test player and finish resource cleanup.
    /// An unresponsive child must not keep the desktop app alive indefinitely.
    fn stop(&mut self) -> Result<bool> {
        if self.child.try_wait()?.is_some() {
            return Ok(true);
        }
        if let Some(stdin) = self.stdin.as_mut() {
            if write_console_lines(stdin, &["quit \"Scout stopped the local test server.\""]).is_ok() {
                for _ in 0..60 {
                    if self.child.try_wait()?.is_some() {
                        return Ok(true);
                    }
                    thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        }
        self.child.kill().context("Could not stop the local FXServer")?;
        self.child.wait()?;
        Ok(false)
    }
}

pub struct HmrManager {
    pub live: Arc<live::LiveDebug>,
    jobs: Arc<Mutex<VecDeque<HmrJob>>>,
    logs: Arc<Mutex<VecDeque<HmrLogLine>>>,
    next_job_id: Arc<Mutex<u64>>,
    last_poll_epoch: Arc<Mutex<Option<u64>>>,
    bridge_running: Arc<Mutex<bool>>,
    fx_proc: Arc<Mutex<Option<FxProcess>>>,
    /// Per-install secret the companion must send with every bridge request.
    token: Arc<String>,
    /// Last time a request arrived from a server without the right token.
    last_unauthorized_epoch: Arc<Mutex<Option<u64>>>,
}

impl Default for HmrManager {
    fn default() -> Self {
        Self::new()
    }
}

impl HmrManager {
    pub fn new() -> Self {
        let data_dir = crate::app_data_root();
        let token = load_or_create_token(&data_dir);
        Self::with_token(token, data_dir.join("debug-recovery.bin"))
    }

    fn with_token(token: String, journal: PathBuf) -> Self {
        let mgr=Self::offline(token,journal);
        mgr.start_bridge_server();
        mgr
    }

    // Model evaluation and tool tests never need a real connection to a game.
    // They must not claim the desktop bridge port or load a user's debug journal.
    #[cfg(test)]
    pub(crate) fn for_harness() -> Self {
        Self::offline(generate_token(),std::env::temp_dir().join(format!("scout-harness-{}.bin",generate_token())))
    }

    fn offline(token:String,journal:PathBuf) -> Self {
        Self {
            live: Arc::new(live::LiveDebug::new(journal)),
            jobs: Arc::new(Mutex::new(VecDeque::new())),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(400))),
            next_job_id: Arc::new(Mutex::new(1)),
            last_poll_epoch: Arc::new(Mutex::new(None)),
            bridge_running: Arc::new(Mutex::new(false)),
            fx_proc: Arc::new(Mutex::new(None)),
            token: Arc::new(token),
            last_unauthorized_epoch: Arc::new(Mutex::new(None)),
        }
    }

    pub fn push_log(&self, source: &str, level: &str, message: impl Into<String>) {
        push_log_shared(&self.logs, source, level, message.into());
    }

    fn bridge_shared(&self) -> BridgeShared {
        BridgeShared {
            live: self.live.clone(),
            jobs: self.jobs.clone(),
            logs: self.logs.clone(),
            last_poll: self.last_poll_epoch.clone(),
            last_unauthorized: self.last_unauthorized_epoch.clone(),
            token: self.token.clone(),
        }
    }

    fn start_bridge_server(&self) {
        let shared = self.bridge_shared();
        let logs = self.logs.clone();
        let running = self.bridge_running.clone();

        let addr = format!("127.0.0.1:{HMR_BRIDGE_PORT}");
        let server = match tiny_http::Server::http(&addr) {
            Ok(server) => server,
            Err(err) => {
                self.push_log("ide", "warn", format!("HMR bridge could not bind {addr}: {err}"));
                return;
            }
        };
        shared.live.start();
        *running.lock().unwrap() = true;
        self.push_log("ide", "info", format!("Scout HMR Bridge listening on http://{addr}"));

        thread::spawn(move || {
            // A manager can be closed and reopened in the same process. Release the
            // listener and live-debug state even when no more requests arrive.
            while *running.lock().unwrap() {
                let mut req = match server.recv_timeout(std::time::Duration::from_millis(200)) {
                    Ok(Some(request)) => request,
                    Ok(None) => continue,
                    Err(error) => {
                        *running.lock().unwrap() = false;
                        push_log_shared(&logs, "ide", "error", format!("HMR bridge stopped: {error}"));
                        break;
                    }
                };
                let url = req.url().to_string();
                let method = req.method().as_str().to_string();
                let headers: Vec<(String, String)> = req
                    .headers()
                    .iter()
                    .map(|h| (h.field.as_str().as_str().to_string(), h.value.as_str().to_string()))
                    .collect();
                let mut raw = String::new();
                if method == "POST" {
                    // Telemetry lines are short; never read an unbounded body.
                    let _ = req.as_reader().take(64 * 1024).read_to_string(&mut raw);
                }
                let (status, body) = shared.handle(&method, &url, &headers, &raw);
                let _ = req.respond(
                    tiny_http::Response::from_string(body)
                        .with_status_code(status)
                        .with_header(json_content_type()),
                );
            }
        });
    }

    pub fn status(&self) -> HmrStatus {
        let last = *self.last_poll_epoch.lock().unwrap();
        let age = last.map(|t| now_epoch().saturating_sub(t));
        let companion_connected = age.map(|a| a <= 4).unwrap_or(false);
        let unauthorized_recently = self
            .last_unauthorized_epoch
            .lock()
            .unwrap()
            .map(|t| now_epoch().saturating_sub(t) <= 10)
            .unwrap_or(false);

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
            companion_needs_update: !companion_connected && unauthorized_recently,
        }
    }

    pub fn recent_logs(&self) -> Vec<HmrLogLine> {
        self.logs.lock().unwrap().iter().cloned().collect()
    }

    /// Console lines logged after line number `seq` (0 for everything still kept).
    pub fn logs_after(&self, seq: u64) -> Vec<HmrLogLine> {
        self.logs.lock().unwrap().iter().filter(|l| l.seq > seq).cloned().collect()
    }

    /// The number of the newest console line, or 0 when none has been logged.
    pub fn last_log_seq(&self) -> u64 {
        LOG_SEQ.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn clear_logs(&self) {
        self.logs.lock().unwrap().clear();
    }

    pub fn queue_reload(&self, resource: String, dependents: Vec<String>) -> HmrJob {
        self.queue_reload_for_file(resource, dependents, None)
    }

    /// Reloads `resource` on the server and reports what happened in `HmrJob::outcome`:
    /// delivered to a running server, queued until one connects, failed, or dropped.
    pub fn queue_reload_for_file(
        &self,
        resource: String,
        dependents: Vec<String>,
        file: Option<String>,
    ) -> HmrJob {
        // The name ends up in an FXServer console line (`ensure <name>`) and may come from an AI
        // model, so anything that is not a plain resource name is refused before it goes anywhere.
        if !is_valid_resource_name(&resource) {
            let reason = invalid_name_reason(&resource);
            return self.reject_job(resource, file, reason);
        }
        // The companion would stop itself mid-reload and never come back.
        if resource.eq_ignore_ascii_case(COMPANION_RESOURCE) {
            return self.reject_job(
                resource,
                file,
                "Restart your server to load changes to Live Reload itself.".into(),
            );
        }
        if self.live.busy(&resource) || dependents.iter().any(|name| self.live.busy(name)) {
            return self.reject_job(resource,file,"Detach the live debugger before reloading the resource.".into());
        }
        let (dependents, skipped): (Vec<String>, Vec<String>) = dependents.into_iter().partition(|d| {
            is_valid_resource_name(d) && !d.eq_ignore_ascii_case(COMPANION_RESOURCE)
        });
        if !skipped.is_empty() {
            self.push_log(
                "ide",
                "warn",
                format!(
                    "Ignored {} dependent script name(s) that cannot be reloaded",
                    skipped.len()
                ),
            );
        }

        let mut job = HmrJob {
            id: self.next_id(),
            kind: JOB_KIND_RELOAD.into(),
            resource: resource.clone(),
            file,
            dependents: dependents.clone(),
            error: None,
            outcome: ReloadOutcome::Queued,
            queued_at: now_epoch(),
        };

        let status = self.status();
        if status.companion_connected {
            if self.enqueue(job.clone()) == Enqueued::Dropped {
                self.mark_dropped(&mut job);
            } else {
                job.outcome = ReloadOutcome::Delivered;
                self.push_log(
                    "scout-hmr",
                    "hmr",
                    if dependents.is_empty() {
                        format!("Reloading {} in game", resource)
                    } else {
                        format!(
                            "Reloading {} and {} script(s) that depend on it in game",
                            resource,
                            dependents.len()
                        )
                    },
                );
            }
        } else if status.fxserver_running {
            let ensure = format!("ensure {}", resource);
            match self.send_fxserver_lines(&["refresh", &ensure]) {
                Ok(()) => {
                    job.outcome = ReloadOutcome::Delivered;
                    self.push_log("fxserver", "hmr", format!("Asked the server to reload {}", resource));
                }
                Err(err) => {
                    let reason = format!("Could not reload {}. {}", resource, err);
                    self.push_log("ide", "error", reason.clone());
                    job.outcome = ReloadOutcome::Failed;
                    job.error = Some(reason);
                }
            }
        } else if status.companion_needs_update {
            let reason = format!(
                "Could not reload {}. Live Reload on your server is out of date: click Update Live Reload, then restart your server.",
                resource
            );
            self.push_log("ide", "error", reason.clone());
            job.outcome = ReloadOutcome::Failed;
            job.error = Some(reason);
        } else if self.enqueue(job.clone()) == Enqueued::Dropped {
            self.mark_dropped(&mut job);
        } else {
            job.outcome = ReloadOutcome::Queued;
            self.push_log(
                "ide",
                "info",
                format!(
                    "{} will reload when your server connects (within {} seconds)",
                    resource, JOB_MAX_AGE_SECS
                ),
            );
        }
        job
    }

    fn mark_dropped(&self, job: &mut HmrJob) {
        let reason = format!(
            "Could not reload {}. Too many reloads are already waiting for your server ({} max). Save again in a moment.",
            job.resource, MAX_PENDING_JOBS
        );
        self.push_log("ide", "error", reason.clone());
        job.outcome = ReloadOutcome::Dropped;
        job.error = Some(reason);
    }

    fn next_id(&self) -> u64 {
        let mut id_guard = self.next_job_id.lock().unwrap();
        let id = *id_guard;
        *id_guard += 1;
        id
    }

    /// Adds a job to the pending queue (see `enqueue_job` for the coalescing rules).
    fn enqueue(&self, job: HmrJob) -> Enqueued {
        enqueue_job(&mut self.jobs.lock().unwrap(), job, now_epoch())
    }

    /// Refuses a job: nothing is queued and nothing is sent to FXServer. The caller gets a job with
    /// `kind: "rejected"`, `id: 0`, outcome `failed` and the reason in `error`.
    fn reject_job(&self, resource: String, file: Option<String>, reason: String) -> HmrJob {
        self.push_log("ide", "error", reason.clone());
        HmrJob {
            id: 0,
            kind: JOB_KIND_REJECTED.into(),
            resource,
            file,
            dependents: Vec::new(),
            error: Some(reason),
            outcome: ReloadOutcome::Failed,
            queued_at: 0,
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
                for_each_lossy_line(BufReader::new(stdout), |raw| {
                    let (line, colour_level) = clean_fx_line(&raw);
                    if line.trim().is_empty() {
                        return;
                    }
                    let level = if is_listing_notice(&line) {
                        "warn"
                    } else {
                        colour_level.unwrap_or_else(|| classify_fx_log_level(&line))
                    };
                    push_log_shared(&logs, "fxserver", level, line);
                });
            });
        }

        if let Some(stderr) = child.stderr.take() {
            let logs = self.logs.clone();
            thread::spawn(move || {
                for_each_lossy_line(BufReader::new(stderr), |raw| {
                    let (line, _) = clean_fx_line(&raw);
                    if !line.trim().is_empty() {
                        push_log_shared(&logs, "fxserver", "error", line);
                    }
                });
            });
        }

        *self.fx_proc.lock().unwrap() = Some(FxProcess { child, stdin, server_cfg: Some(server_cfg.clone()) });
        self.push_log(
            "ide",
            "hmr",
            format!("Started FXServer (PID {}) from {}", pid, data_dir.display()),
        );
        Ok(format!("Started FXServer (PID {})", pid))
    }

    pub fn stop_fxserver(&self) -> Result<String> {
        self.live.shutdown();
        let mut guard = self.fx_proc.lock().unwrap();
        if let Some(proc_state) = guard.as_mut() {
            let graceful = proc_state.stop()?;
            *guard = None;
            let message = if graceful { "Stopped local FXServer." } else {
                "FXServer did not respond to quit. Stopped the local process."
            };
            self.push_log("ide", if graceful { "info" } else { "warn" }, message);
            Ok(message.into())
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

        // RedM's own processes only: RDR2 story mode or FiveM being open is no reason not to start it.
        if redm_open() {
            return Ok("RedM is already open.".into());
        }

        // With the server running here, RedM joins it as soon as the game has loaded.
        let address = self.running_server_address();
        let mut cmd = Command::new(&bin);
        #[cfg(debug_assertions)]
        if std::env::var_os("SCOUT_TEST_HOME").is_some() {
            // The automated desktop's test browser profile belongs only to Scout.
            cmd.env_remove("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS")
                .env_remove("WEBVIEW2_USER_DATA_FOLDER")
                .env_remove("SCOUT_TEST_HOME");
        }
        if let Some(addr) = &address {
            cmd.args(["+connect", addr]);
        }
        cmd.spawn()
            .with_context(|| format!("Failed launching RedM at {:?}", bin))?;

        let message = match &address {
            Some(addr) => format!("Starting RedM. It joins your server ({addr}) as soon as the game has loaded."),
            None => "Starting RedM. Start your server, then press F8 in game and type: connect 127.0.0.1:30120".to_string(),
        };
        self.push_log("ide", "hmr", message.clone());
        Ok(message)
    }

    /// Closes every RedM process (the launcher, the game and its helpers) and opens RedM
    /// again, joining the server this app started. For a RedM that froze while starting.
    pub fn restart_redm(&self) -> Result<String> {
        close_redm()?;
        let started = self.launch_redm()?;
        let rest = started.strip_prefix("Starting RedM. ").unwrap_or(&started);
        let message = format!("Closed RedM and started it again. {rest}");
        self.push_log("ide", "hmr", message.clone());
        Ok(message)
    }

    /// `127.0.0.1:<port>` of the server this app started, from its server.cfg.
    pub fn running_server_address(&self) -> Option<String> {
        if !self.status().fxserver_running {
            return None;
        }
        let cfg = self.fx_proc.lock().ok()?.as_ref()?.server_cfg.clone()?;
        let text = std::fs::read_to_string(cfg).ok()?;
        Some(format!("127.0.0.1:{}", server_port_from_cfg(&text)))
    }
}

impl Drop for HmrManager {
    fn drop(&mut self) {
        if let Ok(mut running) = self.bridge_running.lock() {
            *running = false;
        }
        self.live.shutdown();
        if let Ok(mut guard) = self.fx_proc.lock() {
            if let Some(mut proc_state) = guard.take() {
                let _ = proc_state.stop();
            }
        }
    }
}

impl HmrManager {

    /// Sends ONE console command to FXServer. Only the first line of `cmd` is sent: everything from
    /// the first line break on is dropped, so a pasted or generated multi-line string cannot run
    /// extra commands. `ensure` / `restart` / `start` / `stop` lines must name exactly one valid
    /// resource (FXServer splits console input on `;`, so a folder name could carry a second command).
    pub fn send_fxserver_command(&self, cmd: &str) -> Result<()> {
        self.send_fxserver_lines(&[cmd])
    }

    /// Writes each entry as its own console line (internal sequences such as `refresh` then
    /// `ensure <resource>`). Every entry is cut down to a single line first, and resource commands
    /// are checked before anything is written.
    fn send_fxserver_lines(&self, lines: &[&str]) -> Result<()> {
        for line in lines {
            check_console_line(line)?;
        }
        let mut guard = self.fx_proc.lock().unwrap();
        if let Some(ref mut proc_state) = *guard {
            if let Some(ref mut stdin) = proc_state.stdin {
                write_console_lines(stdin, lines)?;
                for line in lines {
                    self.push_log("ide", "info", format!("> {}", redact_console_line(single_console_line(line))));
                }
                return Ok(());
            }
        }
        anyhow::bail!("FXServer is not running.")
    }

    /// The token this install expects from the companion (also written into `server.cfg`).
    pub fn bridge_token(&self) -> &str {
        &self.token
    }

    /// 1-click installs (or updates) the `scout-hmr` companion resource in the opened RedM server
    /// and writes this install's token into `server.cfg`. Safe to run again: files are rewritten,
    /// the `ensure` line is added once and an old token line is replaced.
    pub fn install_companion(&self, workspace_root: &Path) -> Result<String> {
        let cfg_path = find_server_cfg(workspace_root);
        let data_dir = cfg_path
            .as_deref()
            .and_then(Path::parent)
            .unwrap_or(workspace_root)
            .to_path_buf();
        let resources_dir = if data_dir.join("resources").is_dir() {
            data_dir.join("resources")
        } else if workspace_root.join("resources").is_dir() {
            workspace_root.join("resources")
        } else {
            workspace_root.to_path_buf()
        };
        let target = resources_dir.join("[scout]").join(COMPANION_RESOURCE);
        fs::create_dir_all(target.join("server"))?;
        fs::create_dir_all(target.join("client"))?;

        fs::write(target.join("fxmanifest.lua"), SCOUT_HMR_MANIFEST)?;
        fs::write(target.join("server").join("main.lua"), SCOUT_HMR_SERVER)?;
        fs::write(target.join("server").join("debug.lua"), SCOUT_HMR_DEBUG)?;
        fs::write(target.join("client").join("main.lua"), SCOUT_HMR_CLIENT)?;

        let msg = if let Some(cfg_path) = cfg_path {
            let cfg_name = cfg_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("server.cfg");
            let added = ensure_in_server_cfg(&cfg_path, COMPANION_RESOURCE)?;
            upsert_token_in_server_cfg(&cfg_path, &self.token)?;
            ensure_refresh_ace_in_server_cfg(&cfg_path)?;
            let mut m = if added {
                format!("Live Reload is set up and added to {}.", cfg_name)
            } else {
                "Live Reload is updated.".to_string()
            };
            if self.status().fxserver_running {
                let set_token = token_convar_line(&self.token);
                match self.send_fxserver_lines(&[&set_token, REFRESH_ACE_LINE, "refresh", "ensure scout-hmr"]) {
                    Ok(()) => m.push_str(" It is running on your server now."),
                    Err(_) => m.push_str(" Restart your server to finish."),
                }
            } else {
                m.push_str(" It turns on the next time you start your server.");
            }
            *self.last_unauthorized_epoch.lock().unwrap() = None;
            self.push_log("ide", "hmr", m.clone());
            m
        } else {
            let m = format!(
                "Live Reload was copied to {}, but no server.cfg was found. Add `ensure scout-hmr` and `{}` to your server config.",
                target.display(),
                token_convar_line(&self.token)
            );
            self.push_log("ide", "warn", format!(
                "Live Reload was copied to {}, but no server.cfg was found.",
                target.display()
            ));
            m
        };

        Ok(msg)
    }

    /// Makes a script that lives outside the linked test server visible to it: creates a directory
    /// junction `<server-data>/resources/[scout-linked]/<name>` pointing at `resource_dir`.
    /// Nothing is done when the script is already inside the server's `resources` folder or the
    /// link already points at it. Refuses (and changes nothing) when the server already has a
    /// different resource with the same name.
    pub fn link_script_into_server(&self, resource_dir: &Path, server_root: &Path) -> Result<LinkResult> {
        let result = link_script_into_server(resource_dir, server_root)?;
        if let LinkResult::Linked(ref link) = result {
            self.push_log(
                "ide",
                "hmr",
                format!(
                    "Linked {} into your test server ({}) so Live Reload can load it",
                    resource_dir.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(),
                    link.display()
                ),
            );
        }
        Ok(result)
    }

    /// Live Reload for a saved file. Returns `None` when the file is not part of a resource or is
    /// a kind of file that needs no reload (`.sql`, `.md`, `.txt`, `.scout/`). Every file kind,
    /// `config.lua` included, gets a normal reload: file contents are never sent to the server.
    /// With `server_root` (a linked test server), a script outside that server is first linked
    /// into it so the server can see the saved files.
    pub fn reload_for_saved_file(
        &self,
        file_path: &Path,
        dependents: Vec<String>,
        server_root: Option<&Path>,
    ) -> Option<HmrJob> {
        if !is_live_reload_file(file_path) {
            return None;
        }
        let resource_dir = find_owning_resource_dir(file_path)?;
        let resource = resource_dir.file_name()?.to_string_lossy().to_string();
        let file = file_path.file_name().map(|n| n.to_string_lossy().to_string());

        if let Some(root) = server_root {
            if is_valid_resource_name(&resource) && !resource.eq_ignore_ascii_case(COMPANION_RESOURCE) {
                if let Err(err) = self.link_script_into_server(&resource_dir, root) {
                    let reason = format!("Could not reload {}. {}", resource, err);
                    return Some(self.reject_job(resource, file, reason));
                }
            }
        }
        Some(self.queue_reload_for_file(resource, dependents, file))
    }
}

/// Ensures `ensure <resource_name>` is present (uncommented) in a `server.cfg`.
/// Returns `Ok(true)` if the directive was appended, `Ok(false)` if already active.
fn ensure_in_server_cfg(cfg_path: &Path, resource_name: &str) -> Result<bool> {
    ensure_in_server_cfg_with_note(cfg_path, resource_name, "Scout IDE Live Reload helper (dev only)")
}

/// Like [`ensure_in_server_cfg`], with the comment line written above the new `ensure` line.
pub(crate) fn ensure_in_server_cfg_with_note(cfg_path: &Path, resource_name: &str, note: &str) -> Result<bool> {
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
    updated.push_str(&format!("{nl}# {note}{nl}ensure {resource_name}{nl}"));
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
    /// The queue was full, so the job was not kept.
    Dropped,
}

/// Adds `job` to the pending queue, keeping the queue small:
/// - jobs older than `JOB_MAX_AGE_SECS` are thrown away first;
/// - a reload replaces every waiting job for the same resource; dependents of a replaced reload
///   are carried over so they still get restarted;
/// - the queue never holds more than `MAX_PENDING_JOBS`: when it is full, the new job is not kept
///   (and the caller is told, so the user is not told it will reload).
fn enqueue_job(queue: &mut VecDeque<HmrJob>, mut job: HmrJob, now: u64) -> Enqueued {
    expire_jobs(queue, now);

    let mut replaced = false;
    let mut carried_dependents: Vec<String> = Vec::new();
    queue.retain(|old| {
        if old.resource != job.resource {
            return true;
        }
        replaced = true;
        carried_dependents.extend(old.dependents.iter().cloned());
        false
    });
    for dep in carried_dependents {
        if !job.dependents.contains(&dep) {
            job.dependents.push(dep);
        }
    }

    if !replaced && queue.len() >= MAX_PENDING_JOBS {
        return Enqueued::Dropped;
    }
    queue.push_back(job);
    if replaced {
        Enqueued::Replaced
    } else {
        Enqueued::Added
    }
}

/// Removes jobs queued more than `JOB_MAX_AGE_SECS` before `now`; returns how many were removed.
fn expire_jobs(queue: &mut VecDeque<HmrJob>, now: u64) -> usize {
    let before = queue.len();
    queue.retain(|j| now.saturating_sub(j.queued_at) <= JOB_MAX_AGE_SECS);
    before - queue.len()
}

/// Everything the companion should run now: waiting jobs that are not too old. Older ones are
/// discarded and counted.
fn take_fresh_jobs(queue: &mut VecDeque<HmrJob>, now: u64) -> (Vec<HmrJob>, usize) {
    let expired = expire_jobs(queue, now);
    (queue.drain(..).collect(), expired)
}

/// Why a reload was refused for a name that cannot be used in a console line.
fn invalid_name_reason(name: &str) -> String {
    if name.is_empty() {
        "Could not reload: no script name was given.".to_string()
    } else {
        format!(
            "Could not reload `{}`: it is not a valid script name. Script names can only contain letters, numbers, `_`, `-` and `.`.",
            printable_preview(name)
        )
    }
}

/// Checks a console line before it is written to FXServer. `ensure` / `restart` / `start` /
/// `stop` must be followed by exactly one valid resource name: FXServer splits console input on
/// `;`, so `ensure my;quit` would otherwise run `quit`.
fn check_console_line(line: &str) -> Result<()> {
    let line = single_console_line(line);
    let mut parts = line.split_whitespace();
    let Some(cmd) = parts.next() else {
        return Ok(());
    };
    let cmd = cmd.trim_matches('"').to_ascii_lowercase();
    // `ensure;quit` or `"ensure;quit"` would still reach the console as two commands.
    let base = cmd.split(';').next().unwrap_or("");
    if !matches!(base, "ensure" | "restart" | "start" | "stop") {
        return Ok(());
    }
    let rest: Vec<&str> = parts.collect();
    let name = rest.join(" ");
    if cmd != base || rest.len() != 1 || !is_valid_resource_name(rest[0]) {
        if name.is_empty() {
            anyhow::bail!("No script name was given after `{}`.", base);
        }
        anyhow::bail!(
            "`{}` is not a valid script name. Script names can only contain letters, numbers, `_`, `-` and `.`.",
            printable_preview(&name)
        );
    }
    Ok(())
}

/// `set scout_hmr_token "<token>"`, the line that hands the companion its token.
fn token_convar_line(token: &str) -> String {
    format!("set {} \"{}\"", TOKEN_CONVAR, token)
}

/// Keeps the token out of the visible log.
fn redact_console_line(line: &str) -> String {
    let mut parts = line.split_whitespace();
    if let (Some(cmd), Some(var)) = (parts.next(), parts.next()) {
        if cmd.eq_ignore_ascii_case("set") && var.trim_matches('"') == TOKEN_CONVAR {
            return format!("set {} \"(hidden)\"", TOKEN_CONVAR);
        }
    }
    line.to_string()
}

/// Writes `set scout_hmr_token "<token>"` into a `server.cfg`, replacing any older token line.
/// A new line goes right before `ensure scout-hmr` (so the token is set before the resource
/// starts) or at the end. Returns `Ok(true)` when the file changed.
fn upsert_token_in_server_cfg(cfg_path: &Path, token: &str) -> Result<bool> {
    let raw = fs::read_to_string(cfg_path)
        .with_context(|| format!("Failed reading {}", cfg_path.display()))?;
    let nl = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let wanted = token_convar_line(token);

    let mut lines: Vec<String> = raw.lines().map(str::to_string).collect();
    let is_token_line = |l: &str| {
        let mut p = l.split_whitespace();
        matches!(
            (p.next(), p.next()),
            (Some(c), Some(v)) if (c.eq_ignore_ascii_case("set") || c.eq_ignore_ascii_case("sets") || c.eq_ignore_ascii_case("setr"))
                && v.trim_matches('"') == TOKEN_CONVAR
        )
    };
    let is_companion_ensure = |l: &str| {
        let code = l.split('#').next().unwrap_or("");
        let mut p = code.split_whitespace();
        matches!(
            (p.next(), p.next()),
            (Some(c), Some(r)) if (c.eq_ignore_ascii_case("ensure") || c.eq_ignore_ascii_case("start"))
                && r.trim_matches('"').trim_matches('\'') == COMPANION_RESOURCE
        )
    };

    let token_lines: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| is_token_line(l.trim_start()))
        .map(|(i, _)| i)
        .collect();

    if let Some((&first, others)) = token_lines.split_first() {
        if others.is_empty() && lines[first].trim() == wanted {
            return Ok(false);
        }
        lines[first] = wanted;
        for &i in others.iter().rev() {
            lines.remove(i);
        }
    } else if let Some(i) = lines.iter().position(|l| is_companion_ensure(l.trim_start())) {
        lines.insert(i, wanted);
    } else {
        lines.push(wanted);
    }

    let mut updated = lines.join(nl);
    updated.push_str(nl);
    fs::write(cfg_path, updated)
        .with_context(|| format!("Failed updating {}", cfg_path.display()))?;
    Ok(true)
}

/// Adds the `refresh` permission line for Live Reload once, right before `ensure scout-hmr`
/// (or at the end). Returns `Ok(true)` when the file changed.
fn ensure_refresh_ace_in_server_cfg(cfg_path: &Path) -> Result<bool> {
    let raw = fs::read_to_string(cfg_path)
        .with_context(|| format!("Failed reading {}", cfg_path.display()))?;
    let squash = |l: &str| l.split('#').next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
    if raw.lines().any(|l| squash(l) == REFRESH_ACE_LINE) {
        return Ok(false);
    }
    let nl = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = raw.lines().map(str::to_string).collect();
    let ensure_at = lines.iter().position(|l| {
        let s = squash(l);
        s == format!("ensure {}", COMPANION_RESOURCE) || s == format!("start {}", COMPANION_RESOURCE)
    });
    match ensure_at {
        Some(i) => lines.insert(i, REFRESH_ACE_LINE.to_string()),
        None => lines.push(REFRESH_ACE_LINE.to_string()),
    }
    let mut updated = lines.join(nl);
    updated.push_str(nl);
    fs::write(cfg_path, updated).with_context(|| format!("Failed updating {}", cfg_path.display()))?;
    Ok(true)
}

/// Reads this install's bridge token from `<data_dir>/hmr_token`, creating it the first time.
fn load_or_create_token(data_dir: &Path) -> String {
    let path = data_dir.join("hmr_token");
    if let Ok(existing) = fs::read_to_string(&path) {
        let t = existing.trim();
        if t.len() >= 32 && t.chars().all(|c| c.is_ascii_hexdigit()) {
            return t.to_string();
        }
    }
    let token = generate_token();
    let _ = fs::create_dir_all(data_dir);
    let _ = fs::write(&path, &token);
    token
}

/// 64 hex characters derived from the OS-seeded keys of `RandomState` plus time and process id.
fn generate_token() -> String {
    use sha2::{Digest, Sha256};
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let mut hasher = Sha256::new();
    for i in 0..8u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        hasher.update(h.finish().to_le_bytes());
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Why a bridge request was accepted or refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BridgeAuth {
    Ok,
    /// `Host` is not `127.0.0.1:47321` / `localhost:47321` (DNS rebinding).
    BadHost,
    /// Sent by a web browser (has `Origin` / `Sec-Fetch-*`): web pages never talk to the bridge.
    FromBrowser,
    /// No token: a companion installed before tokens existed, or `server.cfg` lacks the line.
    MissingToken,
    /// A token from another install.
    WrongToken,
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Checks `Host`, browser markers and (when `need_token`) the token header.
fn check_bridge_request(headers: &[(String, String)], token: &str, need_token: bool) -> BridgeAuth {
    let host_ok = header(headers, "Host")
        .map(|h| {
            let h = h.trim().to_ascii_lowercase();
            h == format!("127.0.0.1:{}", HMR_BRIDGE_PORT) || h == format!("localhost:{}", HMR_BRIDGE_PORT)
        })
        .unwrap_or(false);
    if !host_ok {
        return BridgeAuth::BadHost;
    }
    if header(headers, "Origin").is_some()
        || header(headers, "Sec-Fetch-Site").is_some()
        || header(headers, "Sec-Fetch-Mode").is_some()
    {
        return BridgeAuth::FromBrowser;
    }
    if !need_token {
        return BridgeAuth::Ok;
    }
    match header(headers, TOKEN_HEADER).map(str::trim) {
        None | Some("") => BridgeAuth::MissingToken,
        Some(given) if constant_time_eq(given.as_bytes(), token.as_bytes()) => BridgeAuth::Ok,
        Some(_) => BridgeAuth::WrongToken,
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// State the bridge thread shares with `HmrManager`.
struct BridgeShared {
    live: Arc<live::LiveDebug>,
    jobs: Arc<Mutex<VecDeque<HmrJob>>>,
    logs: Arc<Mutex<VecDeque<HmrLogLine>>>,
    last_poll: Arc<Mutex<Option<u64>>>,
    last_unauthorized: Arc<Mutex<Option<u64>>>,
    token: Arc<String>,
}

impl BridgeShared {
    /// Answers one bridge request: returns the HTTP status and JSON body.
    fn handle(&self, method: &str, url: &str, headers: &[(String, String)], body: &str) -> (u16, String) {
        let is_health = method == "GET" && url.starts_with("/health");
        match check_bridge_request(headers, &self.token, !is_health) {
            BridgeAuth::Ok => {}
            BridgeAuth::BadHost | BridgeAuth::FromBrowser => {
                return (403, r#"{"error":"forbidden"}"#.into());
            }
            BridgeAuth::MissingToken | BridgeAuth::WrongToken => {
                let now = now_epoch();
                let previous = self.last_unauthorized.lock().unwrap().replace(now);
                // Say it once per episode, not every half second.
                if previous.map(|t| now.saturating_sub(t) > 30).unwrap_or(true) {
                    push_log_shared(
                        &self.logs,
                        "ide",
                        "error",
                        "Your server's copy of Live Reload is out of date, so Scout IDE ignored it. Click Update Live Reload, then restart your server.".into(),
                    );
                }
                return (401, r#"{"error":"token_required"}"#.into());
            }
        }

        if is_health {
            return (200, serde_json::json!({ "ok": true, "service": "scout-hmr-bridge" }).to_string());
        }
        if method == "GET" && url.starts_with("/poll") {
            *self.last_poll.lock().unwrap() = Some(now_epoch());
            *self.last_unauthorized.lock().unwrap() = None;
            let (fresh, expired) = take_fresh_jobs(&mut self.jobs.lock().unwrap(), now_epoch());
            if expired > 0 {
                push_log_shared(
                    &self.logs,
                    "ide",
                    "info",
                    format!(
                        "Skipped {} reload(s) saved more than {} seconds before your server connected",
                        expired, JOB_MAX_AGE_SECS
                    ),
                );
            }
            return (200, serde_json::json!({ "jobs": fresh }).to_string());
        }
        if method == "POST" && url == "/debug" {
            return self.live.poll(body);
        }
        if method == "POST" && url.starts_with("/telemetry") {
            *self.last_poll.lock().unwrap() = Some(now_epoch());
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
                let level = v
                    .get("level")
                    .and_then(|x| x.as_str())
                    .filter(|l| matches!(*l, "info" | "hmr" | "warn" | "error"))
                    .unwrap_or("info");
                let src = v
                    .get("source")
                    .and_then(|x| x.as_str())
                    .filter(|s| matches!(*s, "server" | "client"))
                    .unwrap_or("scout-hmr");
                let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("");
                if !msg.is_empty() {
                    let msg = printable_line(msg, 600);
                    // The server starts a script even when one of its files fails to load, so a
                    // "Reloaded X" report is checked against the console lines since the reload.
                    let (level, msg) = match reload_error_since_request(&self.logs, &msg) {
                        Some(err) => ("error", err),
                        None => (level, msg),
                    };
                    push_log_shared(&self.logs, src, level, msg);
                }
            }
            return (200, r#"{"ok":true}"#.into());
        }
        (404, r#"{"error":"not_found"}"#.into())
    }
}

/// For a "Reloaded <name>…" report, looks back through the console to the matching
/// "Reloading <name>" line for an error loading one of that script's files. Returns the message
/// to show instead, e.g. "Reloaded money, but server/main.lua has an error: …".
fn reload_error_since_request(logs: &Arc<Mutex<VecDeque<HmrLogLine>>>, report: &str) -> Option<String> {
    let rest = report.strip_prefix("Reloaded ")?;
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .collect();
    if name.is_empty() {
        return None;
    }
    let started = format!("Reloading {}", name);
    let marker = format!("@{}/", name);
    let environments = format!("creating script environments for {}", name.to_ascii_lowercase());
    // A file the script lists but the server could not load, such as `@oxmysql/lib/MySQL.lua`
    // when oxmysql is not installed. Found below the "Creating script environments" line of
    // this start, which is seen after it when reading back.
    let mut missing: Option<String> = None;
    let guard = logs.lock().unwrap();
    for line in guard.iter().rev().take(200) {
        let m = &line.message;
        if m.starts_with(&started) {
            break;
        }
        let lower = m.to_ascii_lowercase();
        if let Some(at) = lower.find("failed to load script ") {
            let file = m[at + "failed to load script ".len()..].trim().trim_end_matches('.');
            missing = Some(file.to_string());
            continue;
        }
        if lower.contains(&environments) {
            if let Some(file) = missing.take() {
                let owner = file
                    .strip_prefix('@')
                    .and_then(|f| f.split('/').next())
                    .filter(|o| !o.eq_ignore_ascii_case(&name));
                return Some(match owner {
                    Some(owner) => format!(
                        "Reloaded {}, but it could not load {}. Install and start {} before it, or remove that line from fxmanifest.lua.",
                        name, file, owner
                    ),
                    None => format!(
                        "Reloaded {}, but it could not load {}. Check that the file exists and is listed correctly in fxmanifest.lua.",
                        name, file
                    ),
                });
            }
            continue;
        }
        let is_error = lower.contains("error parsing script")
            || lower.contains("error loading script")
            || lower.contains("script error");
        if is_error && m.contains(&marker) {
            // Keep the useful tail: "server/main.lua:43: unexpected symbol near '='".
            let detail = m.rsplit(&marker).next().unwrap_or(m).trim();
            return Some(format!(
                "Reloaded {}, but {} Fix it and save again.",
                name,
                if detail.is_empty() {
                    "one of its files has an error.".to_string()
                } else {
                    format!("it has an error: {}.", detail.trim_end_matches('.'))
                }
            ));
        }
    }
    None
}

/// One line of at most `max` characters, control characters replaced by spaces.
fn printable_line(text: &str, max: usize) -> String {
    let mut out: String = text
        .chars()
        .take(max)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.chars().count() > max {
        out.push_str("...");
    }
    out
}

/// What `link_script_into_server` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkResult {
    /// The script is already inside the server's `resources` folder.
    AlreadyInServer,
    /// The link already existed and points at the script.
    AlreadyLinked(PathBuf),
    /// A new link was created at this path.
    Linked(PathBuf),
}

/// The `resources` folder of the server at `server_root` (next to its `server.cfg`).
fn server_resources_dir(server_root: &Path) -> Result<PathBuf> {
    let data_dir = find_server_cfg(server_root)
        .and_then(|cfg| cfg.parent().map(Path::to_path_buf))
        .context("Could not find server.cfg in your test server folder.")?;
    let resources = data_dir.join("resources");
    if !resources.is_dir() {
        anyhow::bail!("Could not find the resources folder of your test server ({}).", resources.display());
    }
    Ok(resources)
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Looks for a resource folder called `name` under `dir`, descending into `[category]` folders
/// the way FXServer does. `skip` is not reported (our own link).
fn find_resource_named(dir: &Path, name: &str, skip: &Path, depth: u32) -> Option<PathBuf> {
    if depth > 6 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let is_skipped = path.to_string_lossy().eq_ignore_ascii_case(&skip.to_string_lossy());
        if !path.is_dir() || is_skipped {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.starts_with('[') && file_name.ends_with(']') {
            if let Some(found) = find_resource_named(&path, name, skip, depth + 1) {
                return Some(found);
            }
        } else if file_name.eq_ignore_ascii_case(name)
            && (path.join("fxmanifest.lua").is_file() || path.join("__resource.lua").is_file())
        {
            return Some(path);
        }
    }
    None
}

fn link_script_into_server(resource_dir: &Path, server_root: &Path) -> Result<LinkResult> {
    let name = resource_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| is_valid_resource_name(n))
        .context("This script's folder name cannot be used as a script name on the server.")?;
    let resources = server_resources_dir(server_root)?;

    if let (Ok(script), Ok(res)) = (fs::canonicalize(resource_dir), fs::canonicalize(&resources)) {
        if script.starts_with(&res) {
            return Ok(LinkResult::AlreadyInServer);
        }
    }

    let link_dir = resources.join("[scout-linked]");
    let link = link_dir.join(&name);

    if let Some(existing) = find_resource_named(&resources, &name, &link, 0) {
        if same_path(&existing, resource_dir) {
            return Ok(LinkResult::AlreadyInServer);
        }
        anyhow::bail!(
            "Your test server already has a different script named {} ({}). Rename one of them, or open the server folder and edit that copy.",
            name,
            existing.display()
        );
    }

    if let Ok(meta) = fs::symlink_metadata(&link) {
        if same_path(&link, resource_dir) {
            return Ok(LinkResult::AlreadyLinked(link));
        }
        if meta.file_type().is_symlink() {
            // An old link of ours pointing somewhere else: removing it never touches the target.
            fs::remove_dir(&link)
                .or_else(|_| fs::remove_file(&link))
                .with_context(|| format!("Could not replace the old link at {}.", link.display()))?;
        } else {
            anyhow::bail!(
                "Your test server already has a folder at {}. Move it away so Live Reload can link {} there.",
                link.display(),
                name
            );
        }
    }

    fs::create_dir_all(&link_dir)
        .with_context(|| format!("Could not create {}.", link_dir.display()))?;
    create_dir_link(resource_dir, &link)?;
    Ok(LinkResult::Linked(link))
}

/// Creates a directory junction (Windows, no admin rights needed) or a symlink (elsewhere).
#[cfg(target_os = "windows")]
fn create_dir_link(target: &Path, link: &Path) -> Result<()> {
    let target_s = target.to_string_lossy();
    let link_s = link.to_string_lossy();
    // Both paths go inside double quotes on a cmd.exe line: refuse characters cmd would still
    // interpret there.
    for s in [&target_s, &link_s] {
        if s.contains(['"', '%', '\r', '\n']) || s.chars().any(char::is_control) {
            anyhow::bail!("Could not link the script: its folder path contains characters Windows cannot link ({}).", s);
        }
    }
    let output = Command::new("cmd")
        .raw_arg(format!("/D /C mklink /J \"{}\" \"{}\"", link_s, target_s))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .context("Could not run mklink to link the script into your test server.")?;
    if !output.status.success() || !link.exists() {
        let err = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "Could not link the script into your test server. {}",
            printable_line(err.trim(), 200)
        );
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn create_dir_link(target: &Path, link: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, link)
        .with_context(|| format!("Could not link the script into your test server at {}.", link.display()))
}

/// The folder of the resource owning a file (the nearest parent with `fxmanifest.lua`).
pub fn find_owning_resource_dir(file_path: &Path) -> Option<PathBuf> {
    let mut cur = file_path.parent();
    while let Some(dir) = cur {
        if dir.join("fxmanifest.lua").is_file() || dir.join("__resource.lua").is_file() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

/// True for saved files that should trigger a Live Reload: anything inside a resource except
/// `.sql`, `.md`, `.txt` and files under `.scout/`.
pub fn is_live_reload_file(file_path: &Path) -> bool {
    let lower = file_path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    if lower.contains("/.scout/") || lower.starts_with(".scout/") {
        return false;
    }
    !(lower.ends_with(".sql") || lower.ends_with(".md") || lower.ends_with(".txt"))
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

/// Where RedM is: open or not, on a server or not, and how long it has been frozen while
/// starting, if it has.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RedmState {
    pub open: bool,
    pub joined: bool,
    pub frozen_for_secs: Option<u64>,
    /// It was on a server and lost it (the server stopped, restarted or dropped the player).
    pub left_server: bool,
}

impl RedmState {
    pub fn left_note(&self) -> Option<&'static str> {
        self.left_server
            .then_some("RedM lost the server: it was on it, then the connection dropped (the server stopped or restarted).")
    }

    /// "RedM looks frozen: nothing new in its log for 6 minutes, and it has not joined a server."
    pub fn frozen_note(&self) -> Option<String> {
        self.frozen_for_secs.map(|secs| {
            format!(
                "RedM looks frozen while starting: nothing new in its log for {}, and it has not joined a server.",
                game_log::spoken_duration(secs)
            )
        })
    }
}

pub fn redm_state() -> RedmState {
    let open = redm_open();
    let dir = game_log::redm_logs_dir();
    let session = if open { dir.as_deref().map(game_log::session).unwrap_or_default() } else { Default::default() };
    let joined = session.on_server;
    let frozen_for_secs = if open && !joined {
        dir.as_deref().and_then(game_log::frozen_while_starting)
    } else {
        None
    };
    RedmState { open, joined, frozen_for_secs, left_server: session.joined_once && !joined }
}

/// RedM's processes all start with "RedM": RedM.exe, RedM_b1491_GTAProcess.exe and its helpers.
fn redm_open() -> bool {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/NH", "/FI", "IMAGENAME eq RedM*"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Ok(out) = cmd.output() {
            return String::from_utf8_lossy(&out.stdout).to_ascii_lowercase().contains("redm");
        }
    }
    false
}

/// Ends every RedM process and waits up to 15 seconds for them to be gone.
fn close_redm() -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/IM", "RedM*"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        for _ in 0..30 {
            if !redm_open() {
                // Give Windows a moment to free the game's files and ports.
                thread::sleep(std::time::Duration::from_secs(2));
                return Ok(());
            }
            thread::sleep(std::time::Duration::from_millis(500));
        }
        anyhow::bail!("RedM did not close. Close it from Task Manager, then try again.")
    }
    #[cfg(not(target_os = "windows"))]
    anyhow::bail!("Closing RedM is only supported on Windows.")
}

/// The port players join on: the first `endpoint_add_tcp` line, or the default 30120.
fn server_port_from_cfg(cfg: &str) -> u16 {
    cfg.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !l.starts_with("//"))
        .find_map(|l| {
            let rest = l.strip_prefix("endpoint_add_tcp")?;
            let addr = rest.trim().trim_matches('"');
            addr.rsplit(':').next()?.trim_matches('"').parse::<u16>().ok()
        })
        .unwrap_or(30120)
}

pub(crate) fn find_server_cfg(root: &Path) -> Option<PathBuf> {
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

/// FXServer colours its console with terminal codes (`ESC[38;5;66m` and so on) and pads the
/// channel name (`[           resources]`). Return the plain text, with the padding removed,
/// and the level the colour stood for: red is an error, yellow a warning.
fn clean_fx_line(raw: &str) -> (String, Option<&'static str>) {
    let mut out = String::with_capacity(raw.len());
    let mut level = None;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        if chars.peek() != Some(&'[') {
            continue; // a lone ESC
        }
        chars.next();
        let mut params = String::new();
        for p in chars.by_ref() {
            if p.is_ascii_alphabetic() || p == '~' {
                if p == 'm' {
                    let codes: Vec<&str> = params.split(';').collect();
                    // Plain colour codes only; skip the numbers inside 38;5;n and 38;2;r;g;b.
                    let mut i = 0;
                    while i < codes.len() {
                        match codes[i] {
                            "38" | "48" => i += if codes.get(i + 1) == Some(&"5") { 3 } else { 5 },
                            "31" | "91" => {
                                level = Some("error");
                                i += 1;
                            }
                            "33" | "93" if level.is_none() => {
                                level = Some("warn");
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                }
                break;
            }
            params.push(p);
        }
    }
    // "[           resources] text" -> "[resources] text"
    let tidy = match (out.find('['), out.find(']')) {
        (Some(0), Some(end)) => format!("[{}]{}", out[1..end].trim(), &out[end + 1..]),
        _ => out,
    };
    (tidy.trim_end().to_string(), level)
}

/// FXServer's notes about the public server list and Cfx portal details. They matter for a
/// public server, but on a test server they are expected, so they are shown as notes, not errors.
fn is_listing_notice(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("server list query returned an error")
        || lower.contains("sv_listingipoverride")
        || lower.contains("server metadata has moved to the cfx portal")
        || lower.contains("[server notice: portal server metadata]")
}

fn classify_fx_log_level(line: &str) -> &'static str {
    let lower = line.to_ascii_lowercase();
    if lower.contains("error") || lower.contains("exception") || lower.contains("failed to load script") {
        "error"
    } else if lower.contains("warn") || lower.contains("hitch") {
        "warn"
    } else if lower.contains("started resource") || lower.contains("scout hmr") {
        "hmr"
    } else {
        "info"
    }
}

static LOG_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn push_log_shared(logs: &Arc<Mutex<VecDeque<HmrLogLine>>>, source: &str, level: &str, message: String) {
    let mut guard = logs.lock().unwrap();
    if guard.len() >= 400 {
        guard.pop_front();
    }
    guard.push_back(HmrLogLine {
        seq: LOG_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1,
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

    const TEST_TOKEN: &str = "0123456789abcdef0123456789abcdef";

    /// A manager without the HTTP bridge thread, so tests never touch the real bridge port.
    fn test_manager() -> HmrManager {
        HmrManager {
            live:Arc::new(live::LiveDebug::new(PathBuf::new())),
            jobs: Arc::new(Mutex::new(VecDeque::new())),
            logs: Arc::new(Mutex::new(VecDeque::new())),
            next_job_id: Arc::new(Mutex::new(1)),
            last_poll_epoch: Arc::new(Mutex::new(None)),
            bridge_running: Arc::new(Mutex::new(false)),
            fx_proc: Arc::new(Mutex::new(None)),
            token: Arc::new(TEST_TOKEN.to_string()),
            last_unauthorized_epoch: Arc::new(Mutex::new(None)),
        }
    }

    fn reload(id: u64, resource: &str, dependents: &[&str]) -> HmrJob {
        reload_at(id, resource, dependents, now_epoch())
    }

    fn reload_at(id: u64, resource: &str, dependents: &[&str], queued_at: u64) -> HmrJob {
        HmrJob {
            id,
            kind: JOB_KIND_RELOAD.into(),
            resource: resource.into(),
            file: None,
            dependents: dependents.iter().map(|d| d.to_string()).collect(),
            error: None,
            outcome: ReloadOutcome::Queued,
            queued_at,
        }
    }

    fn queued(mgr: &HmrManager) -> Vec<HmrJob> {
        mgr.jobs.lock().unwrap().iter().cloned().collect()
    }

    /// Pretends the companion polled just now.
    fn mark_companion_connected(mgr: &HmrManager) {
        *mgr.last_poll_epoch.lock().unwrap() = Some(now_epoch());
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "scout_hmr_{}_{}_{}",
            tag,
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `<dir>/<name>/fxmanifest.lua` plus the given files.
    fn make_resource(dir: &Path, name: &str, files: &[&str]) -> PathBuf {
        let res = dir.join(name);
        fs::create_dir_all(&res).unwrap();
        fs::write(res.join("fxmanifest.lua"), "fx_version 'cerulean'\n").unwrap();
        for f in files {
            let p = res.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "-- file\n").unwrap();
        }
        res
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
        assert_eq!(job.outcome, ReloadOutcome::Failed);
        let reason = job.error.expect("a rejected job explains why");
        assert!(reason.starts_with("Could not"), "{reason}");
        assert!(reason.contains("not a valid script name"), "{reason}");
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
    fn queue_reload_refuses_live_reload_itself() {
        let mgr = test_manager();
        for name in ["scout-hmr", "Scout-HMR"] {
            let job = mgr.queue_reload(name.into(), Vec::new());
            assert_eq!(job.kind, "rejected");
            assert_eq!(job.outcome, ReloadOutcome::Failed);
            assert_eq!(
                job.error.as_deref(),
                Some("Restart your server to load changes to Live Reload itself.")
            );
        }
        // Never restarted as someone else's dependent either.
        let job = mgr.queue_reload("bcc-stables".into(), vec!["scout-hmr".into(), "vorp_core".into()]);
        assert_eq!(job.dependents, vec!["vorp_core"]);
        assert_eq!(queued(&mgr).len(), 1);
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
    fn jobs_serialize_without_code_and_with_their_outcome() {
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
                "dependents": ["vorp_core"],
                "outcome": "queued",
            })
        );
    }

    #[test]
    fn console_lines_that_start_scripts_need_one_valid_name() {
        for ok in [
            "ensure bcc-stables",
            "restart vorp_core",
            "STOP feather.menu",
            "start a",
            "status",
            "refresh",
            "say hello; world",
            "",
        ] {
            assert!(check_console_line(ok).is_ok(), "{ok:?} should be allowed");
        }
        for bad in [
            "ensure x;quit",
            "ensure x; add_principal identifier.license:abc group.admin",
            "restart a b",
            "stop \"a;quit\"",
            "ensure;quit",
            "ensure",
            "\"ensure\" x;quit",
            "ensure caf\u{e9}",
        ] {
            let err = check_console_line(bad).expect_err(bad).to_string();
            assert!(err.contains("script name"), "{bad:?}: {err}");
            assert!(!err.contains('\n'));
        }
    }

    #[test]
    fn send_fxserver_command_refuses_an_unsafe_ensure_before_anything_is_written() {
        let mgr = test_manager();
        let mut child = spawn_echo_process();
        let stdin = child.stdin.take();
        *mgr.fx_proc.lock().unwrap() = Some(FxProcess { child, stdin, server_cfg: None });

        let err = mgr.send_fxserver_command("ensure my-folder;quit").unwrap_err();
        assert!(err.to_string().contains("not a valid script name"), "{err}");
        mgr.send_fxserver_command("ensure my-folder").unwrap();
        assert_eq!(finish_echo_process(&mgr), vec!["ensure my-folder"]);
    }

    #[test]
    fn the_token_is_kept_out_of_the_log() {
        assert_eq!(
            redact_console_line(&token_convar_line(TEST_TOKEN)),
            "set scout_hmr_token \"(hidden)\""
        );
        assert_eq!(redact_console_line("ensure a"), "ensure a");
    }

    // ---------- reload outcomes ----------

    #[test]
    fn outcome_is_queued_when_no_server_is_connected() {
        let mgr = test_manager();
        let job = mgr.queue_reload("bcc-stables".into(), Vec::new());
        assert_eq!(job.outcome, ReloadOutcome::Queued);
        assert!(job.error.is_none());
        assert_eq!(queued(&mgr).len(), 1);
    }

    #[test]
    fn outcome_is_delivered_when_the_server_is_connected() {
        let mgr = test_manager();
        mark_companion_connected(&mgr);
        let job = mgr.queue_reload("bcc-stables".into(), Vec::new());
        assert_eq!(job.outcome, ReloadOutcome::Delivered);
        assert_eq!(queued(&mgr).len(), 1, "the server picks it up on its next poll");
    }

    #[test]
    fn outcome_is_dropped_when_too_many_reloads_are_waiting() {
        let mgr = test_manager();
        for i in 0..MAX_PENDING_JOBS {
            assert_eq!(mgr.queue_reload(format!("res{i}"), Vec::new()).outcome, ReloadOutcome::Queued);
        }
        let job = mgr.queue_reload("one-too-many".into(), Vec::new());
        assert_eq!(job.outcome, ReloadOutcome::Dropped);
        assert!(job.error.as_deref().unwrap().starts_with("Could not reload one-too-many"));
        assert_eq!(queued(&mgr).len(), MAX_PENDING_JOBS);
        // Saving a script that is already waiting still works: it replaces its own job.
        assert_eq!(mgr.queue_reload("res0".into(), Vec::new()).outcome, ReloadOutcome::Queued);
    }

    #[test]
    fn outcome_is_failed_when_the_console_write_fails() {
        let mgr = test_manager();
        let mut child = spawn_echo_process();
        // No stdin: the server is running but nothing can be written to it.
        drop(child.stdin.take());
        *mgr.fx_proc.lock().unwrap() = Some(FxProcess { child, stdin: None, server_cfg: None });
        assert!(mgr.status().fxserver_running);

        let job = mgr.queue_reload("bcc-stables".into(), Vec::new());
        assert_eq!(job.outcome, ReloadOutcome::Failed);
        assert!(job.error.as_deref().unwrap().starts_with("Could not reload bcc-stables."));
        assert!(queued(&mgr).is_empty());
        let _ = mgr.stop_fxserver();
    }

    #[test]
    fn outcome_is_failed_and_asks_for_an_update_when_an_old_copy_polls() {
        let mgr = test_manager();
        let shared = mgr.bridge_shared();
        let (status, _) = shared.handle("GET", "/poll", &[host_header()], "");
        assert_eq!(status, 401);
        assert!(mgr.status().companion_needs_update);
        assert!(!mgr.status().companion_connected);

        let job = mgr.queue_reload("bcc-stables".into(), Vec::new());
        assert_eq!(job.outcome, ReloadOutcome::Failed);
        assert!(job.error.as_deref().unwrap().contains("Update Live Reload"));
    }

    // ---------- saved files ----------

    #[test]
    fn saving_config_lua_does_a_normal_reload_and_sends_no_code() {
        let dir = temp_dir("cfg_reload");
        let res = make_resource(&dir, "bcc-stables", &["config.lua"]);
        let mgr = test_manager();
        mark_companion_connected(&mgr);

        let job = mgr
            .reload_for_saved_file(&res.join("config.lua"), Vec::new(), None)
            .expect("config.lua is part of a resource");
        assert_eq!(job.kind, "reload_resource");
        assert_eq!(job.resource, "bcc-stables");
        assert_eq!(job.outcome, ReloadOutcome::Delivered);
        let pending = queued(&mgr);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].kind, "reload_resource");
        let wire = serde_json::to_string(&pending).unwrap();
        assert!(!wire.contains("code"), "{wire}");
        assert!(!wire.contains("-- file"), "{wire}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_resource_file_reloads_except_docs_sql_and_scout_files() {
        let dir = temp_dir("kinds");
        let res = make_resource(
            &dir,
            "bcc-stables",
            &["html/index.html", "html/app.js", "html/style.css", "data.json", "stream/x.ytd",
              "readme.md", "notes.txt", "install.sql", ".scout/flow.json"],
        );
        let mgr = test_manager();
        for f in ["html/index.html", "html/app.js", "html/style.css", "data.json", "stream/x.ytd", "fxmanifest.lua"] {
            assert!(mgr.reload_for_saved_file(&res.join(f), Vec::new(), None).is_some(), "{f}");
        }
        for f in ["readme.md", "notes.txt", "install.sql", ".scout/flow.json"] {
            assert!(mgr.reload_for_saved_file(&res.join(f), Vec::new(), None).is_none(), "{f}");
        }
        // Not inside any resource.
        fs::write(dir.join("loose.lua"), "x").unwrap();
        assert!(mgr.reload_for_saved_file(&dir.join("loose.lua"), Vec::new(), None).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_live_reload_itself_is_refused_plainly() {
        let dir = temp_dir("self");
        let res = make_resource(&dir, "scout-hmr", &["server/main.lua"]);
        let mgr = test_manager();
        let job = mgr.reload_for_saved_file(&res.join("server/main.lua"), Vec::new(), None).unwrap();
        assert_eq!(job.kind, "rejected");
        assert_eq!(job.error.as_deref(), Some("Restart your server to load changes to Live Reload itself."));
        let _ = fs::remove_dir_all(&dir);
    }

    // ---------- linking a script into a test server ----------

    fn make_server(dir: &Path) -> PathBuf {
        let server = dir.join("server");
        fs::create_dir_all(server.join("resources").join("[core]")).unwrap();
        fs::write(server.join("server.cfg"), "ensure chat\n").unwrap();
        server
    }

    #[test]
    fn a_script_outside_the_server_is_linked_once() {
        let dir = temp_dir("link");
        let server = make_server(&dir);
        let script = make_resource(&dir.join("scripts"), "my-script", &["client.lua"]);

        let first = link_script_into_server(&script, &server).unwrap();
        let link = server.join("resources").join("[scout-linked]").join("my-script");
        assert_eq!(first, LinkResult::Linked(link.clone()));
        assert!(link.join("client.lua").is_file(), "the server sees the script's files");
        assert!(same_path(&link, &script));

        // Idempotent.
        assert_eq!(link_script_into_server(&script, &server).unwrap(), LinkResult::AlreadyLinked(link.clone()));

        // Removing the link leaves the script alone.
        fs::remove_dir(&link).unwrap();
        assert!(script.join("client.lua").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_script_inside_the_server_is_not_linked() {
        let dir = temp_dir("inside");
        let server = make_server(&dir);
        let script = make_resource(&server.join("resources").join("[core]"), "my-script", &[]);
        assert_eq!(link_script_into_server(&script, &server).unwrap(), LinkResult::AlreadyInServer);
        assert!(!server.join("resources").join("[scout-linked]").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_clash_with_another_server_script_is_refused() {
        let dir = temp_dir("clash");
        let server = make_server(&dir);
        make_resource(&server.join("resources").join("[core]"), "my-script", &[]);
        let script = make_resource(&dir.join("scripts"), "my-script", &[]);

        let err = link_script_into_server(&script, &server).unwrap_err().to_string();
        assert!(err.contains("already has a different script named my-script"), "{err}");
        assert!(!server.join("resources").join("[scout-linked]").join("my-script").exists());

        // Through the save path: the user is told, nothing is queued.
        let mgr = test_manager();
        let job = mgr
            .reload_for_saved_file(&script.join("fxmanifest.lua"), Vec::new(), Some(&server))
            .unwrap();
        assert_eq!(job.kind, "rejected");
        assert!(job.error.as_deref().unwrap().starts_with("Could not reload my-script."));
        assert!(queued(&mgr).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    // ---------- bridge: token and Host ----------

    fn host_header() -> (String, String) {
        ("Host".into(), "127.0.0.1:47321".into())
    }

    fn token_header(t: &str) -> (String, String) {
        ("X-Scout-Token".into(), t.into())
    }

    #[test]
    fn bridge_accepts_the_right_token_on_either_local_host_name() {
        for host in ["127.0.0.1:47321", "localhost:47321", "LOCALHOST:47321"] {
            let headers = vec![("host".to_string(), host.to_string()), token_header(TEST_TOKEN)];
            assert_eq!(check_bridge_request(&headers, TEST_TOKEN, true), BridgeAuth::Ok, "{host}");
        }
    }

    #[test]
    fn bridge_rejects_missing_or_wrong_tokens() {
        assert_eq!(check_bridge_request(&[host_header()], TEST_TOKEN, true), BridgeAuth::MissingToken);
        assert_eq!(
            check_bridge_request(&[host_header(), token_header("")], TEST_TOKEN, true),
            BridgeAuth::MissingToken
        );
        assert_eq!(
            check_bridge_request(&[host_header(), token_header("nope")], TEST_TOKEN, true),
            BridgeAuth::WrongToken
        );
        let almost = format!("{}0", &TEST_TOKEN[..TEST_TOKEN.len() - 1]);
        assert_eq!(
            check_bridge_request(&[host_header(), token_header(&almost)], TEST_TOKEN, true),
            BridgeAuth::WrongToken
        );
    }

    #[test]
    fn bridge_rejects_other_hosts_and_browsers() {
        for host in ["evil.example:47321", "127.0.0.1", "127.0.0.1:80", "attacker.localhost:47321"] {
            let headers = vec![("Host".to_string(), host.to_string()), token_header(TEST_TOKEN)];
            assert_eq!(check_bridge_request(&headers, TEST_TOKEN, true), BridgeAuth::BadHost, "{host}");
        }
        assert_eq!(check_bridge_request(&[token_header(TEST_TOKEN)], TEST_TOKEN, true), BridgeAuth::BadHost);
        for (k, v) in [("Origin", "https://evil.example"), ("Sec-Fetch-Site", "cross-site"), ("Sec-Fetch-Mode", "no-cors")] {
            let headers = vec![host_header(), token_header(TEST_TOKEN), (k.to_string(), v.to_string())];
            assert_eq!(check_bridge_request(&headers, TEST_TOKEN, true), BridgeAuth::FromBrowser, "{k}");
        }
    }

    #[test]
    fn bridge_handle_answers_401_403_and_only_drains_for_the_right_token() {
        let mgr = test_manager();
        mgr.queue_reload("bcc-stables".into(), Vec::new());
        let shared = mgr.bridge_shared();

        assert_eq!(shared.handle("GET", "/poll", &[host_header()], "").0, 401);
        assert_eq!(shared.handle("GET", "/poll", &[host_header(), token_header("bad")], "").0, 401);
        let rebinding = vec![("Host".to_string(), "evil.example:47321".to_string()), token_header(TEST_TOKEN)];
        assert_eq!(shared.handle("GET", "/poll", &rebinding, "").0, 403);
        let fake = r#"{"level":"info","message":"Server connected"}"#;
        assert_eq!(shared.handle("POST", "/telemetry", &[host_header()], fake).0, 401);
        assert_eq!(queued(&mgr).len(), 1, "refused requests never drain jobs");
        assert!(!mgr.status().companion_connected, "refused requests never count as connected");
        assert!(!mgr.recent_logs().iter().any(|l| l.message == "Server connected"));

        let (status, body) = shared.handle("GET", "/poll", &[host_header(), token_header(TEST_TOKEN)], "");
        assert_eq!(status, 200);
        assert!(body.contains("bcc-stables"), "{body}");
        assert!(queued(&mgr).is_empty());
        assert!(mgr.status().companion_connected);
        assert!(!mgr.status().companion_needs_update);

        // Health needs no token but still checks the host.
        assert_eq!(shared.handle("GET", "/health", &[host_header()], "").0, 200);
        assert_eq!(shared.handle("GET", "/health", &rebinding, "").0, 403);
    }

    #[test]
    fn debug_status_only_accepts_authenticated_companion_posts() {
        let mgr = test_manager();
        let bridge = mgr.bridge_shared();
        let body = r#"{"safe":true,"player":42}"#;
        assert_eq!(bridge.handle("POST", "/debug", &[host_header()], body).0, 401);
        let mut headers = vec![host_header(), token_header(TEST_TOKEN)];
        headers.push(("Origin".into(), "http://localhost".into()));
        assert_eq!(bridge.handle("POST", "/debug", &headers, body).0, 403);
        headers.pop();
        assert_eq!(bridge.handle("POST", "/debug", &headers, "malformed").0, 400);
        assert!(!mgr.live.status().connected);
        assert_eq!(bridge.handle("POST", "/debug", &headers, body).0, 200);
        assert!(mgr.live.status().client);
        assert!(mgr.live.status().private);
    }

    // ---------- job expiry ----------

    #[test]
    fn jobs_older_than_a_minute_are_dropped_when_the_server_polls() {
        let now = 10_000;
        let mut q = VecDeque::new();
        q.push_back(reload_at(1, "old", &[], now - JOB_MAX_AGE_SECS - 1));
        q.push_back(reload_at(2, "edge", &[], now - JOB_MAX_AGE_SECS));
        q.push_back(reload_at(3, "fresh", &[], now - 2));
        let (fresh, expired) = take_fresh_jobs(&mut q, now);
        assert_eq!(expired, 1);
        let names: Vec<&str> = fresh.iter().map(|j| j.resource.as_str()).collect();
        assert_eq!(names, vec!["edge", "fresh"]);
        assert!(q.is_empty());
    }

    #[test]
    fn expired_jobs_do_not_count_against_the_queue_limit() {
        let now = 10_000;
        let mut q = VecDeque::new();
        for i in 0..MAX_PENDING_JOBS as u64 {
            q.push_back(reload_at(i, &format!("old{i}"), &[], now - 120));
        }
        assert_eq!(enqueue_job(&mut q, reload_at(99, "new", &[], now), now), Enqueued::Added);
        assert_eq!(q.len(), 1);
    }

    // ---------- token in server.cfg ----------

    #[test]
    fn a_reload_with_a_broken_file_is_reported_as_an_error() {
        let logs: Arc<Mutex<VecDeque<HmrLogLine>>> = Arc::new(Mutex::new(VecDeque::new()));
        push_log_shared(&logs, "fxserver", "error", "Error parsing script @money/server/main.lua in resource money: @money/server/main.lua:3: unexpected symbol near '='".into());
        push_log_shared(&logs, "scout-hmr", "hmr", "Reloading money in game".into());
        // Only errors after the latest "Reloading" line count: the old one above is ignored.
        assert_eq!(reload_error_since_request(&logs, "Reloaded money"), None);
        push_log_shared(&logs, "fxserver", "error", "Error parsing script @money/server/main.lua in resource money: @money/server/main.lua:4: unexpected symbol near '='".into());
        push_log_shared(&logs, "fxserver", "error", "Error parsing script @other/x.lua in resource other: @other/x.lua:1: boom".into());
        assert_eq!(
            reload_error_since_request(&logs, "Reloaded money").as_deref(),
            Some("Reloaded money, but it has an error: server/main.lua:4: unexpected symbol near '='. Fix it and save again.")
        );
        assert_eq!(reload_error_since_request(&logs, "Reloaded other_script"), None);
        assert_eq!(reload_error_since_request(&logs, "Live Reload connected"), None);
    }

    #[test]
    fn a_reload_missing_a_file_it_lists_is_reported() {
        let logs: Arc<Mutex<VecDeque<HmrLogLine>>> = Arc::new(Mutex::new(VecDeque::new()));
        // Exactly what FXServer printed for a script that lists oxmysql on a server without it.
        push_log_shared(&logs, "scout-hmr", "hmr", "Reloading wild-west-show in game".into());
        push_log_shared(&logs, "fxserver", "info", "[resources] Stopping resource wild-west-show".into());
        push_log_shared(&logs, "fxserver", "info", "[c-scripting-core] Creating script environments for wild-west-show".into());
        push_log_shared(&logs, "fxserver", "info", "[c-scripting-core] Failed to load script @oxmysql/lib/MySQL.lua.".into());
        push_log_shared(&logs, "fxserver", "hmr", "[resources] Started resource wild-west-show".into());
        assert_eq!(
            reload_error_since_request(&logs, "Reloaded wild-west-show").as_deref(),
            Some("Reloaded wild-west-show, but it could not load @oxmysql/lib/MySQL.lua. Install and start oxmysql before it, or remove that line from fxmanifest.lua.")
        );

        // A file of its own that is missing.
        push_log_shared(&logs, "scout-hmr", "hmr", "Reloading wild-west-show in game".into());
        push_log_shared(&logs, "fxserver", "info", "[c-scripting-core] Creating script environments for wild-west-show".into());
        push_log_shared(&logs, "fxserver", "info", "[c-scripting-core] Failed to load script @wild-west-show/client/gone.lua.".into());
        assert!(reload_error_since_request(&logs, "Reloaded wild-west-show").unwrap().contains("Check that the file exists"));

        // A clean start after that reports nothing.
        push_log_shared(&logs, "scout-hmr", "hmr", "Reloading wild-west-show in game".into());
        push_log_shared(&logs, "fxserver", "info", "[c-scripting-core] Creating script environments for wild-west-show".into());
        push_log_shared(&logs, "fxserver", "hmr", "[resources] Started resource wild-west-show".into());
        assert_eq!(reload_error_since_request(&logs, "Reloaded wild-west-show"), None);
    }

    #[test]
    fn public_server_list_notes_are_not_errors() {
        assert!(is_listing_notice("[citizen-server-impl] Server list query returned an error: Cfx failed to reach the server at 1.2.3.4:30120"));
        assert!(is_listing_notice("[citizen-server-impl] -- [server notice: Portal Server Metadata]"));
        assert!(!is_listing_notice("[script:saloon] SCRIPT ERROR: @saloon/server/main.lua:4: attempt to call a nil value"));
    }

    #[test]
    fn redm_joins_the_port_the_server_listens_on() {
        assert_eq!(server_port_from_cfg("endpoint_add_tcp \"0.0.0.0:30120\"\nendpoint_add_udp \"0.0.0.0:30120\""), 30120);
        assert_eq!(server_port_from_cfg("# endpoint_add_tcp \"0.0.0.0:1\"\nendpoint_add_tcp \"0.0.0.0:30125\""), 30125);
        assert_eq!(server_port_from_cfg("sv_hostname test"), 30120);
        assert_eq!(server_port_from_cfg("endpoint_add_tcp \"[::]:40120\""), 40120);
    }

    #[test]
    fn refresh_permission_is_added_once_before_the_ensure_line() {
        let dir = temp_dir("ace_cfg");
        let cfg = dir.join("server.cfg");
        fs::write(&cfg, "ensure chat\r\nensure scout-hmr\r\n").unwrap();
        assert!(ensure_refresh_ace_in_server_cfg(&cfg).unwrap());
        assert_eq!(
            fs::read_to_string(&cfg).unwrap(),
            "ensure chat\r\nadd_ace resource.scout-hmr command.refresh allow\r\nensure scout-hmr\r\n"
        );
        assert!(!ensure_refresh_ace_in_server_cfg(&cfg).unwrap());
        // Written by hand with other spacing or a comment: still counts.
        fs::write(&cfg, "add_ace  resource.scout-hmr command.refresh allow # live reload\nensure scout-hmr\n").unwrap();
        assert!(!ensure_refresh_ace_in_server_cfg(&cfg).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_line_is_added_before_the_ensure_line_and_replaced_on_reinstall() {
        let dir = temp_dir("token_cfg");
        let cfg = dir.join("server.cfg");
        fs::write(&cfg, "ensure chat\r\nensure scout-hmr\r\n").unwrap();

        assert!(upsert_token_in_server_cfg(&cfg, "aaaa").unwrap());
        assert_eq!(
            fs::read_to_string(&cfg).unwrap(),
            "ensure chat\r\nset scout_hmr_token \"aaaa\"\r\nensure scout-hmr\r\n"
        );
        // Same token again: nothing changes.
        assert!(!upsert_token_in_server_cfg(&cfg, "aaaa").unwrap());
        // New token: the old line is replaced, not duplicated.
        assert!(upsert_token_in_server_cfg(&cfg, "bbbb").unwrap());
        let body = fs::read_to_string(&cfg).unwrap();
        assert_eq!(body.matches("scout_hmr_token").count(), 1, "{body}");
        assert!(body.contains("set scout_hmr_token \"bbbb\""));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_writes_files_ensure_line_and_token_idempotently() {
        let dir = temp_dir("install");
        let server = make_server(&dir);
        let mgr = test_manager();
        mgr.install_companion(&server).unwrap();
        mgr.install_companion(&server).unwrap();

        let comp = server.join("resources").join("[scout]").join("scout-hmr");
        let server_lua = fs::read_to_string(comp.join("server").join("main.lua")).unwrap();
        assert!(server_lua.contains("X-Scout-Token"));
        assert!(server_lua.contains("scout-hmr:resourceRestarted"));
        assert!(!server_lua.contains("hotPatch"));
        let client_lua = fs::read_to_string(comp.join("client").join("main.lua")).unwrap();
        assert!(!client_lua.contains("load(code"));
        assert!(!client_lua.contains("TriggerEvent('vorp:SelectedCharacter'"));

        let cfg = fs::read_to_string(server.join("server.cfg")).unwrap();
        assert_eq!(cfg.matches("ensure scout-hmr").count(), 1, "{cfg}");
        assert_eq!(cfg.matches(&format!("set scout_hmr_token \"{TEST_TOKEN}\"")).count(), 1, "{cfg}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_token_is_created_once_and_reused() {
        let dir = temp_dir("token_file");
        let a = load_or_create_token(&dir);
        let b = load_or_create_token(&dir);
        assert_eq!(a, b);
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(generate_token(), generate_token());
        let _ = fs::remove_dir_all(&dir);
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
        *mgr.fx_proc.lock().unwrap() = Some(FxProcess { child, stdin, server_cfg: None });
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
    fn server_console_lines_lose_their_colour_codes() {
        let (text, level) = clean_fx_line("\u{1b}[38;5;73m[ citizen-server-impl] \u{1b}[0m\u{1b}[0m\u{1b}[93mCouldn't find resource hardcap.\u{1b}[0m");
        assert_eq!(text, "[citizen-server-impl] Couldn't find resource hardcap.");
        assert_eq!(level, Some("warn"));
        let (text, level) = clean_fx_line("\u{1b}[38;5;83m[           resources] \u{1b}[0m\u{1b}[0mStarted resource chat");
        assert_eq!(text, "[resources] Started resource chat");
        assert_eq!(level, None, "38;5;83 is a channel colour, not a level");
        let (_, level) = clean_fx_line("\u{1b}[91mSCRIPT ERROR: @x/server.lua:3: boom\u{1b}[0m");
        assert_eq!(level, Some("error"));
        assert_eq!(clean_fx_line("plain line").0, "plain line");
    }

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
        let now = now_epoch();
        let mut q = VecDeque::new();
        assert_eq!(enqueue_job(&mut q, reload(1, "bcc-stables", &[]), now), Enqueued::Added);
        for id in 2..=30 {
            assert_eq!(enqueue_job(&mut q, reload(id, "bcc-stables", &[]), now), Enqueued::Replaced);
        }
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].id, 30, "the newest job is the one kept");
    }

    #[test]
    fn different_resources_keep_their_own_job_in_order() {
        let now = now_epoch();
        let mut q = VecDeque::new();
        enqueue_job(&mut q, reload(1, "a", &[]), now);
        enqueue_job(&mut q, reload(2, "b", &[]), now);
        enqueue_job(&mut q, reload(3, "a", &[]), now);
        let order: Vec<(u64, &str)> = q.iter().map(|j| (j.id, j.resource.as_str())).collect();
        assert_eq!(order, vec![(2, "b"), (3, "a")]);
    }

    #[test]
    fn a_replacing_reload_keeps_the_dependents_of_the_one_it_replaces() {
        let now = now_epoch();
        let mut q = VecDeque::new();
        enqueue_job(&mut q, reload(1, "core", &["shop", "stables"]), now);
        enqueue_job(&mut q, reload(2, "core", &["stables", "bank"]), now);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].dependents, vec!["stables", "bank", "shop"]);
    }

    #[test]
    fn the_queue_is_capped_and_refuses_new_work_when_full() {
        let now = now_epoch();
        let mut q = VecDeque::new();
        let total = MAX_PENDING_JOBS as u64 + 5;
        let mut dropped = 0;
        for id in 1..=total {
            if enqueue_job(&mut q, reload(id, &format!("res{}", id), &[]), now) == Enqueued::Dropped {
                dropped += 1;
            }
        }
        assert_eq!(dropped, 5);
        assert_eq!(q.len(), MAX_PENDING_JOBS);
        assert_eq!(q.front().unwrap().id, 1, "jobs already waiting are kept");
        assert_eq!(q.back().unwrap().id, MAX_PENDING_JOBS as u64);
    }

    #[test]
    fn saving_many_times_with_no_companion_queues_one_reload() {
        let mgr = test_manager();
        let mut last_id = 0;
        for _ in 0..40 {
            let job = mgr.queue_reload("bcc-stables".into(), Vec::new());
            assert_eq!(job.kind, "reload_resource");
            assert_eq!(job.outcome, ReloadOutcome::Queued);
            assert!(job.id > last_id);
            last_id = job.id;
        }
        assert_eq!(mgr.status().queued_jobs, 1);
        assert_eq!(queued(&mgr)[0].id, last_id);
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
