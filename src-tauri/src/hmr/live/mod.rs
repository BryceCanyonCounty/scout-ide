//! Authenticated, cooperative Lua debugging for one selected file and one local runtime.
//! Browser code only talks to Tauri. No debugger endpoint accepts source or expressions.
mod instrument;
mod stage;
#[cfg(test)]
mod tests;

pub(crate) fn has_probe(text: &[u8]) -> bool {
    text.starts_with(stage::PREFIX.as_bytes())
}

use super::{find_owning_resource_dir, generate_token, is_valid_resource_name, COMPANION_RESOURCE};
use crate::harness::paths::{resolve_in_workspace, Access};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Server,
    Client,
}

#[derive(Deserialize)]
pub struct Target {
    pub root: String,
    pub path: String,
    pub content: String,
    pub side: Side,
    pub breaks: Vec<u32>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Local {
    pub name: String,
    pub value: String,
    pub kind: String,
}
#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Frame {
    pub name: String,
    pub file: String,
    pub line: i32,
}

#[derive(Deserialize)]
struct Event {
    kind: String,
    #[serde(default)]
    hit: u32,
    #[serde(default)]
    seq: u32,
    #[serde(default)]
    line: u32,
    #[serde(default)]
    locals: Option<Value>,
    #[serde(default)]
    stack: Option<Value>,
}

#[derive(Deserialize)]
struct Peer {
    safe: bool,
    player: Option<u32>,
    id: Option<String>,
    directory: Option<String>,
    events: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Pause {
    pub line: u32,
    pub hit: u32,
    pub locals: Vec<Local>,
    pub stack: Vec<Frame>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub connected: bool,
    pub private: bool,
    pub client: bool,
    pub recovery: bool,
    pub message: String,
    pub phase: &'static str,
    pub id: Option<String>,
    pub path: Option<String>,
    pub resource: Option<String>,
    pub side: Option<Side>,
    pub pause: Option<Pause>,
    pub breaks: Vec<u32>,
}

struct Session {
    id: String,
    resource: String,
    dir: PathBuf,
    file: PathBuf,
    target: Target,
    original: String,
    program: instrument::Program,
    player: Option<u32>,
    phase: &'static str,
    action: &'static str,
    changed: Instant,
    ui: Instant,
    seq: u32,
    hit: u32,
    pause: Option<Pause>,
    loaded: bool,
    staged: bool,
}

impl Session {
    fn phase(&mut self, phase: &'static str) {
        self.phase = phase;
        self.changed = Instant::now();
    }
    fn release(&mut self, journal: &Path) -> Result<()> {
        if self.staged {
            stage::restore(journal)?;
            self.staged = false;
        }
        Ok(())
    }
    fn wire(&self) -> Value {
        json!({"id":self.id,"resource":self.resource,"side":self.target.side,"phase":self.phase,
            "seq":self.seq,"action":self.action,"breaks":self.target.breaks,"hit":self.hit,"reload":self.loaded})
    }
}

#[derive(Default)]
struct Core {
    peer: Option<Instant>,
    private: bool,
    player: Option<u32>,
    active: Option<Session>,
    message: String,
    recovery: bool,
    owns_bridge: bool,
}
impl Core {
    fn connected(&self) -> bool {
        self.peer
            .is_some_and(|t| t.elapsed() < Duration::from_secs(4))
    }
    fn status(&self) -> Status {
        let s = self.active.as_ref();
        let connected = self.connected();
        Status {
            connected,
            private: connected && self.private,
            client: connected && self.player.is_some(),
            message: self.message.clone(),
            recovery: self.recovery,
            phase: s.map_or("idle", |s| s.phase),
            id: s.map(|s| s.id.clone()),
            path: s.map(|s| s.target.path.clone()),
            resource: s.map(|s| s.resource.clone()),
            side: s.map(|s| s.target.side),
            pause: s.and_then(|s| s.pause.clone()),
            breaks: s.map(|s| s.target.breaks.clone()).unwrap_or_default(),
        }
    }

    fn stop(&mut self, journal: &Path, msg: String) {
        let Some(s) = self.active.as_mut() else {
            return;
        };
        if let Err(e) = s.release(journal) {
            self.message = format!("Debug recovery required. {e:#}");
            self.recovery = true;
            self.active = None;
            return;
        }
        s.action = "stop";
        s.seq += 1;
        s.pause = None;
        s.phase("stopping");
        self.message = msg;
    }
    fn expire(&mut self, journal: &Path) {
        let Some(s) = self.active.as_ref() else {
            return;
        };
        let elapsed = s.changed.elapsed().as_secs();
        if s.phase == "stopping" {
            if elapsed >= 8 {
                self.active = None;
                self.message
                    .push_str(" No restart confirmation. Restart the resource manually.");
            }
            return;
        }
        let reason = if !self.connected() {
            "Debug companion disconnected."
        } else if s.ui.elapsed().as_secs() >= 15 {
            "The IDE stopped responding."
        } else if matches!(s.phase, "inspecting" | "loading") && elapsed >= 25 {
            "No probe started. Check the file, runtime and manifest."
        } else if s.phase == "resuming" && elapsed >= 8 {
            "No resume confirmation."
        } else if s.phase == "paused" && elapsed >= 115 {
            "The pause reached its time limit."
        } else {
            return;
        };
        self.stop(journal, reason.into());
    }
}

pub struct LiveDebug {
    journal: PathBuf,
    state: Mutex<Core>,
}

impl LiveDebug {
    pub(super) fn new(journal: PathBuf) -> Self {
        Self {
            journal,
            state: Mutex::new(Core::default()),
        }
    }

    // Only the owner of the local bridge may recover a previous session.
    pub(super) fn start(self: &Arc<Self>) {
        let mut state = self.state.lock().unwrap();
        state.owns_bridge = true;
        if self.journal.exists() {
            match stage::restore(&self.journal) {
                Ok(()) => state.message = "Recovered an interrupted live debug reload.".into(),
                Err(e) => {
                    state.recovery = true;
                    state.message = format!("{e:#}");
                }
            }
        }
        drop(state);
        let weak = Arc::downgrade(self);
        std::thread::spawn(move || {
            while let Some(hub) = weak.upgrade() {
                hub.state.lock().unwrap().expire(&hub.journal);
                drop(hub);
                std::thread::sleep(Duration::from_millis(400));
            }
        });
    }

    pub fn status(&self) -> Status {
        let mut c = self.state.lock().unwrap();
        c.expire(&self.journal);
        if let Some(s) = &mut c.active {
            s.ui = Instant::now();
        }
        c.status()
    }

    pub(super) fn busy(&self, name: &str) -> bool {
        self.state
            .lock()
            .unwrap()
            .active
            .as_ref()
            .is_some_and(|s| s.resource.eq_ignore_ascii_case(name))
    }

    /// Keep attach and staging from racing the disk comparison and the writes of
    /// one IDE operation. No checkpoint code is called while handling bridge requests.
    pub(crate) fn guard_edits<'p>(
        &self,
        paths: impl IntoIterator<Item = &'p Path>,
    ) -> Result<impl Drop + '_, String> {
        let state = self.state.lock().unwrap();
        if let Some(session) = state.active.as_ref() {
            for path in paths {
                if path
                    .canonicalize()
                    .is_ok_and(|p| session.file.starts_with(p))
                {
                    return Err("Detach the debugger before changing the attached Lua file.".into());
                }
            }
        }
        Ok(state)
    }

    pub fn during_reload(&self, path: &Path, disk: String) -> String {
        if !disk.starts_with(stage::PREFIX) {
            return disk;
        }
        if let Some(s) = &self.state.lock().unwrap().active {
            if disk == s.program.generated && path.canonicalize().is_ok_and(|p| p == s.file) {
                return s.original.clone();
            }
        }
        disk
    }

    pub fn shutdown(&self) {
        let mut c = self.state.lock().unwrap();
        c.stop(&self.journal, "Debugging ended.".into());
        c.active = None;
        c.peer = None;
    }

    pub fn begin(&self, target: Target) -> Result<Status> {
        let file = resolve_in_workspace(Some(&target.root), &target.path, Access::Write)
            .map_err(anyhow::Error::msg)?;
        let leaf = file
            .file_name()
            .context("No file selected")?
            .to_string_lossy()
            .to_lowercase();
        ensure!(
            leaf.ends_with(".lua")
                && !matches!(&*leaf, "fxmanifest.lua" | "__resource.lua")
                && file.symlink_metadata()?.is_file(),
            "Choose a regular Lua script from the resource."
        );
        let dir = find_owning_resource_dir(&file).context("Open a Lua file in a RedM resource.")?;
        let resource = dir
            .file_name()
            .context("Missing resource name")?
            .to_string_lossy()
            .into_owned();
        ensure!(
            is_valid_resource_name(&resource) && !resource.eq_ignore_ascii_case(COMPANION_RESOURCE),
            "Choose a resource other than Live Reload."
        );
        let dir = dir.canonicalize()?;
        let file = file.canonicalize()?;
        ensure!(
            file.starts_with(&dir) && file.metadata()?.len() <= 512 * 1024,
            "Choose a file in this resource under 512 KiB."
        );
        let original = fs::read_to_string(&file)?;
        ensure!(
            original.replace("\r\n", "\n") == target.content.replace("\r\n", "\n"),
            "Save or reload the file before starting live debugging."
        );
        let id = generate_token()[..24].to_string();
        let program =
            instrument::prepare(&original, &id, target.side == Side::Server, &target.breaks)?;
        let mut c = self.state.lock().unwrap();
        ensure!(
            c.owns_bridge && c.connected(),
            "Enable live debugging in the local test server and update Scout Live Reload."
        );
        ensure!(
            !c.recovery,
            "Resolve the interrupted reload before attaching."
        );
        ensure!(
            c.private,
            "Only a private test server with no remote players can be debugged."
        );
        ensure!(
            target.side != Side::Client || c.player.is_some(),
            "Join the private server in RedM first."
        );
        ensure!(
            c.active.is_none(),
            "Detach the previous debug session first."
        );
        c.active = Some(Session {
            id,
            resource,
            dir,
            file,
            target,
            original,
            program,
            player: c.player,
            phase: "inspecting",
            changed: Instant::now(),
            ui: Instant::now(),
            seq: 1,
            hit: 0,
            pause: None,
            action: "run",
            loaded: false,
            staged: false,
        });
        c.message = "Checking which resource is running…".into();
        Ok(c.status())
    }

    pub fn control(
        &self,
        id: &str,
        action: &str,
        hit: Option<u32>,
        breaks: Option<Vec<u32>>,
    ) -> Result<Status> {
        let mut c = self.state.lock().unwrap();
        if action == "recover" && c.owns_bridge && c.recovery && c.active.is_none() {
            let path = stage::export_conflict(&self.journal)?;
            c.message = format!("Original saved separately at {path}");
            c.recovery = false;
            return Ok(c.status());
        }
        c.expire(&self.journal);
        let s = c.active.as_mut().context("No live session.")?;
        ensure!(s.id == id, "This debug session has ended.");
        s.ui = Instant::now();
        match action {
            "stop" => c.stop(&self.journal, "Detached.".into()),
            "breaks" => {
                ensure!(
                    matches!(s.phase, "paused" | "running"),
                    "Wait for the current action to finish."
                );
                let points = breaks.context("Missing breakpoints")?;
                instrument::validate(&s.program.lines, &points)?;
                s.target.breaks = points;
                s.seq += 1;
                s.action = "sync";
            }
            "pause" => {
                ensure!(s.phase == "running", "Wait for the selected file to run.");
                s.action = "pause";
                s.seq += 1;
                c.message = "Waiting for the next executable statement…".into();
            }
            "continue" | "into" | "over" | "out" => {
                ensure!(
                    s.phase == "paused" && Some(s.hit) == hit,
                    "The selected pause is no longer current."
                );
                s.action = match action {
                    "into" => "into",
                    "over" => "over",
                    "out" => "out",
                    _ => "continue",
                };
                s.seq += 1;
                s.phase("resuming");
                c.message = "Resuming…".into();
            }
            _ => bail!("Unknown debugger action."),
        }
        Ok(c.status())
    }

    fn update(&self, c: &mut Core, req: Peer) -> Result<Value> {
        c.expire(&self.journal);
        c.peer = Some(Instant::now());
        c.private = req.safe;
        c.player = req.player;
        let Some(s) = &mut c.active else {
            return Ok(json!({}));
        };
        if req.id.as_deref() != Some(&s.id) {
            ensure!(
                s.phase == "inspecting" || s.phase == "stopping",
                "The companion restarted. Attach again."
            );
            return Ok(s.wire());
        }
        let events = req
            .events
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        if s.phase == "stopping" {
            if events
                .iter()
                .any(|e| e["kind"] == "stopped" || e["kind"] == "failed")
            {
                if events.iter().any(|e| e["kind"] == "failed") {
                    c.message
                        .push_str(" Check the server and restart the resource.");
                }
                c.active = None;
                return Ok(json!({}));
            }
            return Ok(s.wire());
        }
        ensure!(
            req.safe && (s.target.side == Side::Server || req.player == s.player),
            "The connected players changed. The session ended."
        );
        let dir = req
            .directory
            .context("Resource is not running on this server.")?;
        ensure!(
            Path::new(&dir).canonicalize().is_ok_and(|p| p == s.dir),
            "The running resource is not the open resource. Check the server and workspace paths."
        );
        if s.phase == "inspecting" {
            stage::install(&self.journal, &s.file, &s.original, &s.program.generated)?;
            s.staged = true;
            s.loaded = true;
            s.phase("loading");
            c.message = "Loading the instrumented script…".into();
            return Ok(s.wire());
        }
        for raw in events.into_iter().take(12) {
            let Ok(event) = serde_json::from_value::<Event>(raw) else {
                continue;
            };
            match event.kind.as_str() {
                "ready" if s.phase == "loading" => {
                    s.release(&self.journal)?;
                    s.phase("running");
                    c.message = "Attached. Waiting for a breakpoint.".into();
                }
                "paused"
                    if event.hit > s.hit
                        && s.program.lines.contains(&event.line)
                        && matches!(s.phase, "running" | "resuming") =>
                {
                    let locals: Vec<Local> = event
                        .locals
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_default();
                    let stack: Vec<Frame> = event
                        .stack
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_default();
                    s.hit = event.hit;
                    s.pause = Some(Pause {
                        line: event.line,
                        hit: event.hit,
                        locals: locals.into_iter().take(24).collect(),
                        stack: stack.into_iter().take(12).collect(),
                    });
                    s.phase("paused");
                    c.message = format!("Paused before line {}.", event.line);
                }
                "resumed" if s.phase == "resuming" && event.seq == s.seq && event.hit == s.hit => {
                    s.pause = None;
                    s.phase("running");
                    c.message = "Running.".into();
                }
                "skipped" => {
                    c.message = format!(
                        "Line {} was reached outside a yieldable Lua task.",
                        event.line
                    )
                }
                "expired" => bail!("The debugger lease expired. Execution resumed."),
                "failed" => bail!(
                    "The test server could not restart the resource. Check the server console."
                ),
                "unloaded" => bail!("The resource stopped or restarted."),
                _ => {}
            }
        }
        Ok(s.wire())
    }

    pub(super) fn poll(&self, raw: &str) -> (u16, String) {
        let Ok(req) = serde_json::from_str(raw) else {
            return (400, "{}".into());
        };
        let mut c = self.state.lock().unwrap();
        let result = match self.update(&mut c, req) {
            Ok(data) => data,
            Err(e) => {
                c.stop(&self.journal, format!("{e:#}"));
                c.active
                    .as_ref()
                    .map(Session::wire)
                    .unwrap_or_else(|| json!({}))
            }
        };
        (200, result.to_string())
    }
}

#[tauri::command(async)]
pub fn debug_live_status(state: tauri::State<'_, crate::AppState>) -> Status {
    state.hmr.live.status()
}
#[tauri::command(async)]
pub fn debug_live_attach(
    state: tauri::State<'_, crate::AppState>,
    target: Target,
) -> Result<Status, String> {
    state.hmr.live.begin(target).map_err(|e| format!("{e:#}"))
}
#[tauri::command(async)]
pub fn debug_live_control(
    state: tauri::State<'_, crate::AppState>,
    id: String,
    action: String,
    hit: Option<u32>,
    breaks: Option<Vec<u32>>,
) -> Result<Status, String> {
    if action == "enable" || action == "disable" {
        let mut c = state.hmr.live.state.lock().unwrap();
        if c.active.is_some() {
            return Err("Detach the active debugger first.".into());
        }
        let enable = action == "enable";
        let command = if enable {
            "set scout_live_debug 1"
        } else {
            "set scout_live_debug 0"
        };
        state
            .hmr
            .send_fxserver_command(command)
            .map_err(|e| format!("{e:#}"))?;
        c.peer = None;
        c.message = if enable {
            String::new()
        } else {
            "Debugging disabled for this server.".into()
        };
        return Ok(c.status());
    }
    state
        .hmr
        .live
        .control(&id, &action, hit, breaks)
        .map_err(|e| format!("{e:#}"))
}
