use crate::redlookup::{normalize_hex, RedLookupEngine};
use mlua::{
    ffi, ChunkMode, Function, Lua, LuaSerdeExt, LuaOptions, MultiValue, Result as LuaResult, StdLib, Table, Value,
};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::os::raw::{c_int, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------------------------
// Sandbox limits
//
// The simulator runs untrusted Lua (third-party resources, AI-written code), so every run gets:
//   * only the safe standard libraries (no `io`, `package`, `debug`; `os` cut down to 4 functions),
//   * a wall-clock budget enforced from an instruction-count hook,
//   * a Lua heap limit, and
//   * a cap on how much output (logs / trace entries) the script may make the host record.
// ---------------------------------------------------------------------------------------------

/// Wall-clock budget for one simulation run. A script still running after this is cut off.
const SIM_TIME_BUDGET: Duration = Duration::from_secs(3);
/// Maximum Lua heap size for one simulation run.
const SIM_MEMORY_LIMIT_BYTES: usize = 128 * 1024 * 1024;
/// Maximum amount of log / trace text one run may make the simulator record on the Rust side
/// (that memory is outside the Lua heap, so the heap limit alone does not bound it).
const SIM_OUTPUT_LIMIT_BYTES: usize = 16 * 1024 * 1024;
/// Flat cost charged per recorded log / trace entry, on top of its text (approximate).
const SIM_OUTPUT_ENTRY_OVERHEAD: usize = 128;
/// VM instructions executed between two deadline checks while the run is inside its budget.
/// Once the deadline has passed the hook fires on every single instruction instead.
const SIM_HOOK_INSTRUCTION_INTERVAL: c_int = 1000;

/// How long past its time budget a run may take to wind down before the caller stops waiting.
/// The instruction hook cannot fire inside one long built-in call (a pattern match that
/// backtracks for minutes, `table.move` over a huge range), so the caller needs its own clock.
const SIM_HARD_STOP_GRACE: Duration = Duration::from_secs(2);
/// Runs that are stuck in such a call keep a thread busy until the app closes. Past this many
/// the simulator refuses new work instead of piling more on.
const SIM_MAX_STUCK_RUNS: usize = 2;
static SIM_STUCK_RUNS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Copy)]
struct SimLimits {
    time_budget: Duration,
    memory_bytes: usize,
    output_bytes: usize,
}

impl SimLimits {
    const DEFAULT: SimLimits = SimLimits {
        time_budget: SIM_TIME_BUDGET,
        memory_bytes: SIM_MEMORY_LIMIT_BYTES,
        output_bytes: SIM_OUTPUT_LIMIT_BYTES,
    };
}

/// Budget bookkeeping for the simulation running on the current OS thread.
///
/// A run never leaves the thread that started it (the Lua VM is created, used and dropped inside
/// `run_headless_lua_with_limits`), so a thread-local is enough and lets the raw C hook reach it.
#[derive(Clone, Copy)]
struct SimBudget {
    deadline: Option<Instant>,
    time_exceeded: bool,
    output_left: usize,
    output_exceeded: bool,
}

impl SimBudget {
    const IDLE: SimBudget = SimBudget {
        deadline: None,
        time_exceeded: false,
        output_left: usize::MAX,
        output_exceeded: false,
    };
}

/// Its address is the (opaque, metatable-free) error value the budget hook raises.
static SIM_TIME_SENTINEL: u8 = 0;

thread_local! {
    static SIM_BUDGET: Cell<SimBudget> = const { Cell::new(SimBudget::IDLE) };
}

/// Arms the budget for one run and restores the previous state when dropped.
/// Must be created before the `Lua` it protects so that it is dropped after it.
struct SimBudgetGuard {
    previous: SimBudget,
}

impl SimBudgetGuard {
    fn arm(started: Instant, limits: &SimLimits) -> Self {
        let previous = SIM_BUDGET.get();
        SIM_BUDGET.set(SimBudget {
            deadline: started.checked_add(limits.time_budget),
            time_exceeded: false,
            output_left: limits.output_bytes,
            output_exceeded: false,
        });
        SimBudgetGuard { previous }
    }
}

impl Drop for SimBudgetGuard {
    fn drop(&mut self) {
        SIM_BUDGET.set(self.previous);
    }
}

/// Instruction-count hook that enforces the wall-clock budget.
///
/// This is a raw Lua hook rather than `Lua::set_hook` on purpose: Lua copies a thread's hook into
/// every coroutine created from it, but mlua 0.10's own hook trampoline *removes* itself when it
/// fires on any thread other than the one it was installed on, so a script could escape an mlua
/// hook simply by looping inside a coroutine. A raw hook stays active on every coroutine.
///
/// Once the deadline has passed, the hook re-arms itself to fire on every instruction of the
/// thread it fired on and raises an error every time. Catching that error with `pcall` therefore
/// gains nothing: the very next instruction outside the `pcall` raises again, so the error always
/// reaches the top of the script.
///
/// Lua keeps hooks switched off on a thread from the moment a hook raises until a protected call
/// catches the error. `SANDBOX_PRELUDE` makes sure no script code can run in that window (see the
/// `xpcall` and coroutine sections there), and the error value raised here is deliberately not a
/// string: mlua's traceback handler calls `__tostring` on error values, and a script can install
/// a `__tostring` on the shared string metatable.
unsafe extern "C-unwind" fn sim_budget_hook(state: *mut ffi::lua_State, _ar: *mut ffi::lua_Debug) {
    if (*_ar).event == ffi::LUA_HOOKLINE { super::trace::record(state, _ar); }
    let mut budget = SIM_BUDGET.get();
    if !budget.time_exceeded {
        match budget.deadline {
            Some(deadline) if Instant::now() >= deadline => {
                budget.time_exceeded = true;
                SIM_BUDGET.set(budget);
            }
            _ => return,
        }
    }
    // SAFETY: `state` is the live Lua thread the VM is calling this hook for. Changing the hook
    // from inside a hook is allowed by Lua. Pushing a light userdata cannot allocate or fail.
    // `lua_error` does not return (it unwinds to the nearest protected call); no value with a
    // destructor is alive in this frame.
    ffi::lua_sethook(state, Some(sim_budget_hook), ffi::LUA_MASKCOUNT, 1);
    ffi::lua_pushlightuserdata(state, std::ptr::addr_of!(SIM_TIME_SENTINEL) as *mut c_void);
    ffi::lua_error(state);
}

/// Accounts for one log / trace entry of `text_bytes` bytes that a script is about to make the
/// simulator record. Fails (and keeps failing for the rest of the run) once the output cap is hit,
/// so a script cannot grow host memory without bound by flooding `print`, events, natives, etc.
pub(super) fn charge_sim_output(text_bytes: usize) -> LuaResult<()> {
    let mut budget = SIM_BUDGET.get();
    let cost = text_bytes.saturating_add(SIM_OUTPUT_ENTRY_OVERHEAD);
    if budget.output_exceeded || cost > budget.output_left {
        budget.output_exceeded = true;
        SIM_BUDGET.set(budget);
        return Err(mlua::Error::RuntimeError(
            "simulation output limit exceeded".into(),
        ));
    }
    budget.output_left -= cost;
    SIM_BUDGET.set(budget);
    Ok(())
}

/// Hardening applied to a fresh VM before any mock or user code runs.
const SANDBOX_PRELUDE: &str = r#"
-- `os`: keep only the harmless clock / calendar functions.
do
    local keep = { time = true, clock = true, date = true, difftime = true }
    for name in pairs(os) do
        if not keep[name] then os[name] = nil end
    end
end

-- No file access from the base library.
dofile = nil
loadfile = nil

-- `load` stays available for text chunks only: precompiled (binary) chunks are never verified by
-- Lua and can corrupt the VM, so the mode is forced to "t" whatever the caller asked for.
do
    local load = load
    _G.load = function(chunk, chunkname, _mode, ...)
        return load(chunk, chunkname, "t", ...)
    end
end

-- The `package` library is not loaded, so there is nothing `require` could safely load.
function require(name)
    error("require('" .. tostring(name) .. "') is not available in the Scout simulator: scripts cannot load modules or files here", 2)
end

-- `__gc` finalizers run with debug hooks switched off, so the time budget could not stop a
-- finalizer that loops forever. Objects are therefore never registered for finalization: the
-- `__gc` field is hidden while the metatable is attached (Lua only looks at it at that moment)
-- and put back afterwards, so scripts that define `__gc` still load and run normally.
do
    local setmetatable, rawget, rawset, type, pcall, error = setmetatable, rawget, rawset, type, pcall, error
    _G.setmetatable = function(target, mt)
        if type(mt) ~= "table" then return setmetatable(target, mt) end
        local gc = rawget(mt, "__gc")
        if gc == nil then return setmetatable(target, mt) end
        rawset(mt, "__gc", nil)
        local ok, result = pcall(setmetatable, target, mt)
        rawset(mt, "__gc", gc)
        if not ok then error(result, 2) end
        return result
    end
end

-- When the time-budget hook raises its error, Lua leaves hooks switched off on that thread until
-- a protected call catches the error. Two standard-library features would let script code run in
-- that window, where an endless loop could no longer be interrupted. Both are closed here.

-- 1. `xpcall` message handlers run at the point of the error, before it is caught. `xpcall` is
--    therefore rebuilt on `pcall`: the handler runs after the error has been caught. It still
--    receives the error value and its first result is still what `xpcall` returns.
do
    local pcall, type, error = pcall, type, error
    local function handled(handler, ok, ...)
        if ok then return true, ... end
        local _, message = pcall(handler, (...))
        return false, message
    end
    _G.xpcall = function(body, handler, ...)
        if type(handler) ~= "function" then
            error("bad argument #2 to 'xpcall' (function expected, got " .. type(handler) .. ")", 2)
        end
        return handled(handler, pcall(body, ...))
    end
end

-- 2. A coroutine killed by an error keeps its to-be-closed variables pending, and their `__close`
--    handlers run later (`coroutine.close`, or right away for `coroutine.wrap`) on that dead
--    thread. Every coroutine body is therefore run under a `pcall` that re-raises: the error is
--    caught inside the coroutine first, which closes those variables with hooks working again.
do
    local create, wrap = coroutine.create, coroutine.wrap
    local pcall, type, error = pcall, type, error
    local function finish(ok, ...)
        if ok then return ... end
        error((...), 0)
    end
    local function guard(body)
        if type(body) ~= "function" then return body end
        return function(...) return finish(pcall(body, ...)) end
    end
    coroutine.create = function(body) return create(guard(body)) end
    coroutine.wrap = function(body) return wrap(guard(body)) end
end
"#;

/// Builds the sandboxed VM used for one simulation run.
fn create_sandboxed_vm(limits: &SimLimits) -> LuaResult<Lua> {
    // Base library is always present; `io`, `package` and `debug` are deliberately left out.
    // `os` is loaded only so the prelude can keep its four harmless functions.
    let lua = Lua::new_with(
        StdLib::COROUTINE | StdLib::TABLE | StdLib::STRING | StdLib::UTF8 | StdLib::MATH | StdLib::OS,
        LuaOptions::default(),
    )?;
    lua.set_memory_limit(limits.memory_bytes)?;
    lua.load(SANDBOX_PRELUDE)
        .set_name("=scout-sandbox")
        .set_mode(ChunkMode::Text)
        .exec()?;
    // SAFETY: the closure only installs a debug hook on the VM's main thread and leaves the Lua
    // stack untouched. Coroutines created later inherit the hook from the thread creating them.
    unsafe {
        lua.exec_raw::<()>((), |state| {
            ffi::lua_sethook(
                state,
                Some(sim_budget_hook),
                ffi::LUA_MASKCOUNT | super::trace::mask(),
                SIM_HOOK_INSTRUCTION_INTERVAL,
            );
        })?;
    }
    Ok(lua)
}

/// True when `err` is (or wraps) Lua running out of memory, i.e. the heap limit was hit.
fn is_memory_error(err: &mlua::Error) -> bool {
    match err {
        mlua::Error::MemoryError(_) => true,
        mlua::Error::CallbackError { cause, .. } | mlua::Error::WithContext { cause, .. } => {
            is_memory_error(cause)
        }
        _ => false,
    }
}

fn describe_duration(d: Duration) -> String {
    let secs = d.as_secs();
    if secs >= 1 && d.subsec_nanos() == 0 {
        format!("{} second{}", secs, if secs == 1 { "" } else { "s" })
    } else {
        format!("{} ms", d.as_millis())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimLog {
    pub level: String, // "print" | "event" | "native" | "sql" | "framework" | "warn" | "error"
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimNativeCall {
    pub hash: String,
    pub resolved_name: Option<String>,
    pub verified: bool,
    pub args: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimEventCall {
    pub direction: String, // "local" | "server" | "client" | "register" | "rpc"
    pub name: String,
    pub args: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimTimelineEvent {
    pub at_us: u64,
    pub kind: String, // "thread" | "wait" | "native" | "event" | "sql" | "nui" | "print"
    pub label: String,
    pub detail: String,
    pub duration_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimResmonProfile {
    pub estimated_ms: f64,
    pub rating: String, // "excellent" | "good" | "heavy" | "critical"
    pub thread_count: usize,
    pub wait_zero_ticks: usize,
    pub min_wait_ms: i64,
    pub avg_wait_ms: f64,
    pub native_calls: usize,
    pub event_calls: usize,
    pub sql_calls: usize,
    pub advice: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<super::scenario::Evidence>,
    #[serde(default, skip_serializing_if="Vec::is_empty")]
    pub frames: Vec<super::trace::Frame>,
    pub ok: bool,
    pub duration_ms: u64,
    pub logs: Vec<SimLog>,
    pub events: Vec<SimEventCall>,
    pub natives: Vec<SimNativeCall>,
    pub sql_queries: Vec<String>,
    pub timeline: Vec<SimTimelineEvent>,
    pub resmon: SimResmonProfile,
    pub error: Option<String>,
}

/// Real Jenkins one-at-a-time 32-bit hash (matches RAGE / Cfx.re `joaat` and backtick hashes)
pub fn joaat(input: &str) -> u32 {
    let mut hash: u32 = 0;
    for b in input.to_ascii_lowercase().bytes() {
        hash = hash.wrapping_add(b as u32);
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash = hash.wrapping_add(hash << 15);
    hash
}

/// Convert Cfx.re compile-time backtick literals (`` `a_c_horse_arabian_white` ``) into `joaat("...")`
/// so standard Lua 5.4 executes RedM LuaGLM scripts seamlessly.
pub(super) fn preprocess_cfx_backticks(src: &str) -> String {
    let bytes = src.as_bytes();
    if !bytes.contains(&b'`') {
        return src.to_owned();
    }
    let mut out = String::with_capacity(src.len() + 64);
    let (mut start, mut i) = (0, 0);
    while i < bytes.len() {
        let ch = bytes[i];
        if ch == b'\'' || ch == b'"' {
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                i += 1;
                if c == b'\\' {
                    i += 1;
                } else if c == ch {
                    break;
                }
            }
            continue;
        }
        let comment = bytes[i..].starts_with(b"--");
        if comment {
            i += 2;
        }
        if bytes.get(i) == Some(&b'[') {
            let mut j = i + 1;
            while bytes.get(j) == Some(&b'=') {
                j += 1;
            }
            if bytes.get(j) == Some(&b'[') {
                let end = format!("]{}]", &src[i + 1..j]);
                if let Some(n) = src[j + 1..].find(&end) {
                    i = j + 1 + n + end.len();
                    continue;
                }
                break;
            }
        }
        if comment {
            while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                i += 1;
            }
        } else if ch == b'`' {
            let Some(n) = src[i + 1..].find('`') else { break };
            let lit = &src[i + 1..i + 1 + n];
            if lit.contains(['\r', '\n']) {
                break;
            }
            // Slice between ASCII delimiters. Casting UTF-8 bytes to chars corrupts menu text.
            out.push_str(&src[start..i]);
            out.push_str(&format!("joaat({lit:?})"));
            i += n + 2;
            start = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&src[start..]);
    out
}

/// Parse-only Lua 5.4 syntax verification (zero execution, <1ms) returning `(1-based line, message)` on syntax error.
pub fn check_lua_syntax(file_name: &str, source: &str) -> Option<(usize, String)> {
    let lua = Lua::new();
    let preprocessed = preprocess_cfx_backticks(source);
    match lua
        .load(&preprocessed)
        .set_name(file_name)
        .set_mode(ChunkMode::Text)
        .into_function()
    {
        Ok(_) => None,
        Err(err) => {
            let msg = err.to_string();
            let line = extract_lua_error_line(&msg).unwrap_or(1);
            Some((line, clean_lua_error_msg(&msg)))
        }
    }
}

fn extract_lua_error_line(msg: &str) -> Option<usize> {
    // mlua formats syntax errors like `syntax error: [string "..."]:14: unexpected symbol near ...`
    for part in msg.split(':') {
        let t = part.trim();
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = t.parse::<usize>() {
                if n > 0 {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn clean_lua_error_msg(msg: &str) -> String {
    if let Some(idx) = msg.rfind("]:") {
        let tail = &msg[idx + 2..];
        if let Some(colon) = tail.find(':') {
            return tail[colon + 1..].trim().to_string();
        }
    }
    msg.trim().to_string()
}

/// Execute a RedM Lua 5.4 script inside Scout's headless Cfx/Framework mock VM in <15ms.
///
/// The script is untrusted: it runs in a sandboxed VM (no `io` / `package` / `debug`, a 4-function
/// `os`) under `SIM_TIME_BUDGET`, `SIM_MEMORY_LIMIT_BYTES` and `SIM_OUTPUT_LIMIT_BYTES`.
/// Exceeding a limit ends the run with `ok: false` and a plain-language `error`.
pub fn run_headless_lua(
    resource_name: &str,
    file_name: &str,
    source: &str,
    redlookup: Option<&Arc<RedLookupEngine>>,
) -> SimResult {
    run_with_hard_stop(resource_name, file_name, source, redlookup, SimLimits::DEFAULT, SIM_HARD_STOP_GRACE)
}

/// A result for a run that never produced one of its own.
fn stopped_result(started: Instant, error: String) -> SimResult {
    SimResult {
        evidence: None,
        frames: Vec::new(),
        ok: false,
        duration_ms: started.elapsed().as_millis() as u64,
        logs: vec![SimLog { level: "error".into(), message: error.clone() }],
        events: Vec::new(),
        natives: Vec::new(),
        sql_queries: Vec::new(),
        timeline: Vec::new(),
        resmon: SimResmonProfile {
            estimated_ms: 0.0,
            rating: "critical".into(),
            thread_count: 0,
            wait_zero_ticks: 0,
            min_wait_ms: 0,
            avg_wait_ms: 0.0,
            native_calls: 0,
            event_calls: 0,
            sql_calls: 0,
            advice: Vec::new(),
        },
        error: Some(error),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum RunState {
    Running,
    Finished,
    Abandoned,
}

/// Run the simulation on its own thread and never wait longer than the time budget plus `grace`.
///
/// The budget inside the VM stops ordinary runaway scripts. This outer clock covers what it
/// cannot: a script stuck inside a single built-in call. Such a run is abandoned (its thread
/// keeps going until the call returns or the app closes) and the caller gets a plain answer.
fn run_with_hard_stop(
    resource_name: &str,
    file_name: &str,
    source: &str,
    redlookup: Option<&Arc<RedLookupEngine>>,
    limits: SimLimits,
    grace: Duration,
) -> SimResult {
    run_worker(resource_name,file_name,source,redlookup,limits,grace,false,None)
}

pub fn debug_lua(resource_name:&str,file_name:&str,source:&str,redlookup:Option<&Arc<RedLookupEngine>>) -> SimResult {
    run_worker(resource_name,file_name,source,redlookup,SimLimits::DEFAULT,SIM_HARD_STOP_GRACE,true,None)
}

#[test]
fn debugger_records_real_loop_values_without_affecting_normal_execution() {
    let code="local a=0\nfor i=1,3 do\n a=a+i\nend\nprint(a)";
    let result=debug_lua("test","client.lua",code,None);
    assert!(result.ok);
    let hits:Vec<_>=result.frames.iter().filter(|f|f.line==3).collect();
    assert_eq!(hits.len(),3);
    assert!(hits[2].locals.contains(&("a".into(),"3".into())));
    assert!(run_headless_lua("test","client.lua",code,None).frames.is_empty());
}

pub fn run_scenario(resource_name: &str, task: super::scenario::Scenario, redlookup: Option<&Arc<RedLookupEngine>>) -> SimResult {
    run_worker(resource_name, "resource", "", redlookup, SimLimits::DEFAULT, SIM_HARD_STOP_GRACE, false, Some(task))
}

fn run_worker(resource_name:&str,file_name:&str,source:&str,redlookup:Option<&Arc<RedLookupEngine>>,limits:SimLimits,grace:Duration,debug:bool,task:Option<super::scenario::Scenario>) -> SimResult {
    let started = Instant::now();
    if SIM_STUCK_RUNS.load(Ordering::SeqCst) >= SIM_MAX_STUCK_RUNS {
        return stopped_result(
            started,
            "Simulation not started: earlier scripts got stuck and are still running in the background. \
             Restart Scout IDE to use the simulator again."
                .into(),
        );
    }

    let state = Arc::new(Mutex::new(RunState::Running));
    let (tx, rx) = mpsc::channel::<SimResult>();
    let (resource, file, code, engine) =
        (resource_name.to_string(), file_name.to_string(), source.to_string(), redlookup.cloned());
    let worker_state = state.clone();
    let spawned = std::thread::Builder::new()
        .name("scout-simulator".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            if debug { super::trace::start(&file); }
            let mut result = run_headless_lua_with_limits(&resource, &file, &code, engine.as_ref(), limits, task.as_ref());
            if debug { result.frames = super::trace::take(); }
            let _ = tx.send(result);
            let mut st = worker_state.lock().unwrap_or_else(|e| e.into_inner());
            if *st == RunState::Abandoned {
                SIM_STUCK_RUNS.fetch_sub(1, Ordering::SeqCst);
            }
            *st = RunState::Finished;
        });
    if let Err(e) = spawned {
        return stopped_result(started, format!("Simulation not started: could not start a worker thread ({e})."));
    }

    match rx.recv_timeout(limits.time_budget + grace) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Disconnected) => stopped_result(
            started,
            "Simulation stopped: the simulator hit an internal error while running this script.".into(),
        ),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            if *st == RunState::Finished {
                drop(st);
                return rx.recv().unwrap_or_else(|_| {
                    stopped_result(started, "Simulation stopped: the simulator hit an internal error.".into())
                });
            }
            *st = RunState::Abandoned;
            SIM_STUCK_RUNS.fetch_add(1, Ordering::SeqCst);
            stopped_result(
                started,
                format!(
                    "Simulation stopped: the script was still running after {}, inside a single built-in call that \
                     cannot be interrupted. This is usually a text pattern that takes far too long to match \
                     (for example several `.-` or `.*` in a row) or a table function given a huge range.",
                    describe_duration(limits.time_budget + grace)
                ),
            )
        }
    }
}

fn run_headless_lua_with_limits(
    resource_name: &str,
    file_name: &str,
    source: &str,
    redlookup: Option<&Arc<RedLookupEngine>>,
    limits: SimLimits,
    task: Option<&super::scenario::Scenario>,
) -> SimResult {
    let started = Instant::now();
    // Declared before the VM so it is dropped after it: the budget stays armed for the VM's whole life.
    let _budget_guard = SimBudgetGuard::arm(started, &limits);
    let logs = Arc::new(Mutex::new(Vec::<SimLog>::new()));
    let events = Arc::new(Mutex::new(Vec::<SimEventCall>::new()));
    let natives = Arc::new(Mutex::new(Vec::<SimNativeCall>::new()));
    let sql_queries = Arc::new(Mutex::new(Vec::<String>::new()));
    let timeline = Arc::new(Mutex::new(Vec::<SimTimelineEvent>::new()));
    let wait_samples = Arc::new(Mutex::new(Vec::<i64>::new()));
    let thread_count = Arc::new(Mutex::new(0usize));

    let vm = create_sandboxed_vm(&limits);
    let res_name_owned = resource_name.to_string();

    let setup_result: LuaResult<()> = (|| {
        let lua = vm.as_ref().map_err(Clone::clone)?;
        let g = lua.globals();

        // JSON and KVP are VM-local fixtures. No access to the player's real storage.
        let json = lua.create_table()?;
        json.set("encode",lua.create_function(|_, value:Value| {
            let encoded=super::scenario::snapshot(value,0,&mut 2048)?.to_string();
            charge_sim_output(encoded.len())?;
            Ok(encoded)
        })?)?;
        json.set("decode",lua.create_function(|lua, value:String|{
            if value.len()>262144 {return Err(mlua::Error::RuntimeError("JSON exceeds 256 KB".into()));}
            charge_sim_output(value.len())?;
            let v:serde_json::Value=serde_json::from_str(&value).map_err(mlua::Error::external)?;
            lua.to_value(&v)
        })?)?;
        g.set("json",json)?;

        // 1. Capture print()
        {
            let logs_c = logs.clone();
            g.set(
                "print",
                lua.create_function(move |_, args: MultiValue| {
                    let line = args
                        .iter()
                        .map(format_lua_val)
                        .collect::<Vec<_>>()
                        .join("\t");
                    charge_sim_output(line.len())?;
                    logs_c.lock().unwrap().push(SimLog {
                        level: "print".into(),
                        message: line,
                    });
                    Ok(())
                })?,
            )?;
        }

        // 2. joaat & GetHashKey
        g.set(
            "joaat",
            lua.create_function(|_, s: String| Ok(joaat(&s) as i32))?,
        )?;
        g.set(
            "GetHashKey",
            lua.create_function(|_, s: String| Ok(joaat(&s) as i32))?,
        )?;

        // 3. GetCurrentResourceName & source
        g.set(
            "GetCurrentResourceName",
            lua.create_function(move |_, ()| Ok(res_name_owned.clone()))?,
        )?;
        g.set("source", 1)?;

        // 4. LuaGLM vector2 / vector3 / vector4 + distance `#(a - b)` operator support
        lua.load(
            r#"
            local vec_mt = {}
            vec_mt.__index = vec_mt
            function vec_mt.__sub(a, b)
                return setmetatable({ x = (a.x or 0) - (b.x or 0), y = (a.y or 0) - (b.y or 0), z = (a.z or 0) - (b.z or 0) }, vec_mt)
            end
            function vec_mt.__add(a, b)
                return setmetatable({ x = (a.x or 0) + (b.x or 0), y = (a.y or 0) + (b.y or 0), z = (a.z or 0) + (b.z or 0) }, vec_mt)
            end
            function vec_mt.__len(a)
                return math.sqrt((a.x or 0)^2 + (a.y or 0)^2 + (a.z or 0)^2)
            end
            function vec_mt.__tostring(a)
                return string.format("vector3(%.2f, %.2f, %.2f)", a.x or 0, a.y or 0, a.z or 0)
            end
            function vector2(x, y) return setmetatable({ x = x or 0, y = y or 0, z = 0 }, vec_mt) end
            function vector3(x, y, z) return setmetatable({ x = x or 0, y = y or 0, z = z or 0 }, vec_mt) end
            function vector4(x, y, z, w) return setmetatable({ x = x or 0, y = y or 0, z = z or 0, w = w or 0 }, vec_mt) end
            vec2, vec3, vec4 = vector2, vector3, vector4
            "#,
        )
        .exec()?;

        // 5. Thread & Wait simulator (caps infinite game loops cleanly after 2 ticks + records resmon/timeline!)
        let wait_ticks = Arc::new(Mutex::new(0usize));
        {
            let ticks_c = wait_ticks.clone();
            let waits_c = wait_samples.clone();
            let tl_w = timeline.clone();
            let wait_fn = lua.create_function(move |_, ms: Option<i64>| {
                let wait_ms = ms.unwrap_or(0);
                charge_sim_output(0)?;
                waits_c.lock().unwrap().push(wait_ms);
                tl_w.lock().unwrap().push(SimTimelineEvent {
                    at_us: started.elapsed().as_micros() as u64,
                    kind: "wait".into(),
                    label: format!("Wait({}ms)", wait_ms),
                    detail: if wait_ms == 0 {
                        "Every-frame tick yield (0ms)".into()
                    } else {
                        format!("Sleeps thread for {}ms", wait_ms)
                    },
                    duration_us: 12,
                });
                let mut t = ticks_c.lock().unwrap();
                *t += 1;
                if *t >= 2 {
                    return Err(mlua::Error::RuntimeError("__SCOUT_SIM_LOOP_STOP__".into()));
                }
                Ok(())
            })?;
            g.set("Wait", wait_fn.clone())?;

            let ticks_t = wait_ticks.clone();
            let logs_t = logs.clone();
            let tc_c = thread_count.clone();
            let tl_t = timeline.clone();
            let create_thread = lua.create_function(move |_, func: Function| {
                // Up to two entries per thread: its timeline event and its "yielded" log line.
                charge_sim_output(SIM_OUTPUT_ENTRY_OVERHEAD)?;
                let tid = {
                    let mut c = tc_c.lock().unwrap();
                    *c += 1;
                    *c
                };
                let t0 = started.elapsed().as_micros() as u64;
                *ticks_t.lock().unwrap() = 0;
                let res = match func.call::<()>(()) {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        let s = e.to_string();
                        if s.contains("__SCOUT_SIM_LOOP_STOP__") {
                            logs_t.lock().unwrap().push(SimLog {
                                level: "info".into(),
                                message: format!("Thread #{} yielded cleanly after simulated tick cycle", tid),
                            });
                            Ok(())
                        } else {
                            Err(e)
                        }
                    }
                };
                let t1 = started.elapsed().as_micros() as u64;
                tl_t.lock().unwrap().push(SimTimelineEvent {
                    at_us: t0,
                    kind: "thread".into(),
                    label: format!("CreateThread #{}", tid),
                    detail: format!("Simulated in {}µs", t1.saturating_sub(t0)),
                    duration_us: t1.saturating_sub(t0).max(20),
                });
                res
            })?;
            g.set("CreateThread", create_thread.clone())?;

            // Citizen table + InvokeNative wired directly to RedLookup SQLite verification!
            let citizen = lua.create_table()?;
            citizen.set("Wait", wait_fn)?;
            citizen.set("CreateThread", create_thread)?;
            let natives_c = natives.clone();
            let logs_n = logs.clone();
            let tl_n = timeline.clone();
            let rl_opt = redlookup.cloned();
            citizen.set(
                "InvokeNative",
                lua.create_function(move |_, args: MultiValue| {
                    let t0 = started.elapsed().as_micros() as u64;
                    let mut iter = args.iter();
                    let hash_val = iter.next().map(format_lua_val).unwrap_or_default();
                    let norm_hash = if let Ok(num) = hash_val.parse::<u64>() {
                        format!("0x{:016X}", num)
                    } else if let Ok(num) = hash_val.parse::<i64>() {
                        format!("0x{:016X}", num as u64)
                    } else {
                        normalize_hex(&hash_val)
                    };
                    let rest: Vec<String> = iter.map(format_lua_val).collect();
                    // The hash and arguments are stored three times (log, timeline, native list).
                    let args_bytes: usize = rest.iter().map(|a| a.len() + 2).sum();
                    charge_sim_output((norm_hash.len() + args_bytes).saturating_mul(3))?;
                    let mut resolved_name = None;
                    let mut verified = false;
                    if let Some(ref rl) = rl_opt {
                        if let Ok(Some(entry)) = rl.lookup_exact(&norm_hash) {
                            resolved_name = Some(entry.camel_name.unwrap_or(entry.name));
                            verified = true;
                        }
                    }
                    let label = resolved_name.clone().unwrap_or_else(|| norm_hash.clone());
                    logs_n.lock().unwrap().push(SimLog {
                        level: if verified { "native".into() } else { "warn".into() },
                        message: match &resolved_name {
                            Some(n) => format!("InvokeNative {} ✓ {} ({})", norm_hash, n, rest.join(", ")),
                            None => format!("InvokeNative {} ⚠ unverified hash ({})", norm_hash, rest.join(", ")),
                        },
                    });
                    tl_n.lock().unwrap().push(SimTimelineEvent {
                        at_us: t0,
                        kind: "native".into(),
                        label,
                        detail: format!("{} ({})", norm_hash, rest.join(", ")),
                        duration_us: started.elapsed().as_micros().saturating_sub(t0 as u128).max(15) as u64,
                    });
                    natives_c.lock().unwrap().push(SimNativeCall {
                        hash: norm_hash,
                        resolved_name,
                        verified,
                        args: rest.join(", "),
                    });
                    Ok(1i64)
                })?,
            )?;
            citizen.set("ResultAsInteger", lua.create_function(|_, ()| Ok(0))?)?;
            citizen.set("ResultAsFloat", lua.create_function(|_, ()| Ok(0.0f64))?)?;
            citizen.set("ResultAsString", lua.create_function(|_, ()| Ok(""))?)?;
            citizen.set("ReturnResultAnyway", lua.create_function(|_, ()| Ok(true))?)?;
            g.set("Citizen", citizen)?;
        }

        // 6. Cfx NetEvents & Handlers
        {
            let ev_reg = events.clone();
            let register_fn = lua.create_function(move |_, (name, _cb): (String, Option<Function>)| {
                charge_sim_output(name.len())?;
                ev_reg.lock().unwrap().push(SimEventCall {
                    direction: "register".into(),
                    name,
                    args: String::new(),
                });
                Ok(())
            })?;
            g.set("RegisterNetEvent", register_fn.clone())?;
            g.set("RegisterServerEvent", register_fn.clone())?;
            g.set("AddEventHandler", register_fn)?;

            for (fn_name, dir) in [
                ("TriggerEvent", "local"),
                ("TriggerServerEvent", "server"),
                ("TriggerClientEvent", "client"),
            ] {
                let ev_c = events.clone();
                let logs_c = logs.clone();
                let tl_e = timeline.clone();
                let dir_s = dir.to_string();
                g.set(
                    fn_name,
                    lua.create_function(move |_, args: MultiValue| {
                        let mut iter = args.iter();
                        let ev_name = iter.next().map(format_lua_val).unwrap_or_default();
                        let rest = iter.map(format_lua_val).collect::<Vec<_>>().join(", ");
                        // Name and arguments are stored three times (log, timeline, event list).
                        charge_sim_output((ev_name.len() + rest.len()).saturating_mul(3))?;
                        logs_c.lock().unwrap().push(SimLog {
                            level: "event".into(),
                            message: format!("{}('{}'{})", fn_name, ev_name, if rest.is_empty() { "".into() } else { format!(", {}", rest) }),
                        });
                        tl_e.lock().unwrap().push(SimTimelineEvent {
                            at_us: started.elapsed().as_micros() as u64,
                            kind: "event".into(),
                            label: format!("{}('{}')", fn_name, ev_name),
                            detail: rest.clone(),
                            duration_us: 25,
                        });
                        ev_c.lock().unwrap().push(SimEventCall {
                            direction: dir_s.clone(),
                            name: ev_name,
                            args: rest,
                        });
                        Ok(())
                    })?,
                )?;
            }
        }

        // 7. Common RDR3 / Cfx mock helpers (PlayerPedId, GetEntityCoords, StateBags, oxmysql, Framework exports)
        {
            let sql_c = sql_queries.clone();
            let logs_sql = logs.clone();
            let tl_sql = timeline.clone();
            let sql_fn = lua.create_function(move |lua, (query, params): (String, Option<Value>)| {
                let p_str = params.as_ref().map(format_lua_val).unwrap_or_else(|| "{}".into());
                let entry = format!("{}  -- params: {}", query, p_str);
                // The query text is stored three times (log, timeline, query list).
                charge_sim_output(entry.len().saturating_mul(3))?;
                logs_sql.lock().unwrap().push(SimLog {
                    level: "sql".into(),
                    message: entry.clone(),
                });
                tl_sql.lock().unwrap().push(SimTimelineEvent {
                    at_us: started.elapsed().as_micros() as u64,
                    kind: "sql".into(),
                    label: "MySQL Query".into(),
                    detail: query,
                    duration_us: 120,
                });
                sql_c.lock().unwrap().push(entry);
                let empty = lua.create_table()?;
                Ok(empty)
            })?;

            let mysql = lua.create_table()?;
            let await_tbl = lua.create_table()?;
            await_tbl.set("await", sql_fn.clone())?;
            for m in ["query", "prepare", "scalar", "single", "insert", "update", "execute"] {
                let sub = lua.create_table()?;
                if matches!(m, "insert" | "update") {
                    let record = sql_fn.clone();
                    sub.set("await", lua.create_function(move |_, (q, p): (String, Option<Value>)| {
                        record.call::<Table>((q, p))?;
                        Ok(1) // synthetic insert id / affected row count
                    })?)?;
                } else {
                    sub.set("await", sql_fn.clone())?;
                }
                let mt = lua.create_table()?;
                let f = sql_fn.clone();
                mt.set(
                    "__call",
                    lua.create_function(move |lua, (_self, q, p): (Table, String, Option<Value>)| {
                        f.call::<Table>((q, p)).or_else(|_| lua.create_table())
                    })?,
                )?;
                sub.set_metatable(Some(mt));
                mysql.set(m, sub)?;
            }
            g.set("MySQL", mysql)?;
        }

        lua.load(
            r#"
            local kv = {}
            function SetResourceKvp(k,v) kv[k]=v end
            function GetResourceKvpString(k) return kv[k] end
            function DeleteResourceKvp(k) kv[k]=nil end
            function SetModelAsNoLongerNeeded(hash) end
            function GetHashKey(name) return 10 end
            function SetEntityAsMissionEntity(...) end
            function SetEntityHeading(...) end
            function FreezeEntityPosition(...) end
            function SetEntityInvincible(...) end
            function SetBlockingOfNonTemporaryEvents(...) end
            function PlayerPedId() return 101 end
            function PlayerId() return 1 end
            function GetEntityCoords(ent) return vector3(-365.4, 791.2, 116.1) end
            function DoesEntityExist(ent) return true end
            function DoesBlipExist(b) return true end
            function RequestModel(m) return true end
            function HasModelLoaded(m) return true end
            function CreatePed(...) return 201 end
            function CreateObject(...) return 301 end
            function CreateVehicle(...) return 401 end
            function BlipAddForCoords(...) return 501 end
            function SetBlipSprite(...) end
            function RemoveBlip(...) end
            function DeleteEntity(...) end
            function UiPromptRegisterBegin() return 601 end
            function UiPromptSetControlAction(...) end
            function UiPromptSetText(...) end
            function UiPromptSetHoldMode(...) end
            function UiPromptRegisterEnd(...) end
            function UiPromptHasHoldModeCompleted(...) return false end
            function UiPromptHasStandardModeCompleted(...) return false end
            function UiPromptSetStandardMode(...) end
            function UiPromptSetEnabled(...) end
            function UiPromptSetVisible(...) end
            function UiPromptSetGroup(...) end
            function UiPromptSetActiveGroupThisFrame(...) end
            function SetTimeout(ms, cb) end
            function GetClockHours() return 12 end
            function GetPlayerPed(src) return 101 end
            function GetPlayerName(src) return "Scout" end
            function GetResourceState(name) return 'missing' end
            function IsDuplicityVersion() return false end
            function UiPromptDelete(...) end
            -- A single simulated menu. State belongs to this sandbox only.
            do
                local focused, keepInput = false, false
                function SetNuiFocus(value, cursor) focused = value and value ~= 0 or false end
                function SetNuiFocusKeepInput(value) keepInput = value and value ~= 0 or false end
                function IsNuiFocused() return focused end
                function IsNuiFocusKeepingInput() return keepInput end
            end
            function SendNUIMessage(payload) print("[NUI] SendNUIMessage dispatched") end
            function RegisterNUICallback(name, cb) end
            function RegisterCommand(name, cb, restricted) end
            function GetPlayerIdentifierByType(id, kind) return kind .. ':scout-' .. tostring(id) end
            function GetGameTimer() return 100 end
            function CreateVarString(p0, p1, str) return str end

            GlobalState = {}
            LocalPlayer = { state = {} }
            function Player(src) return { state = {} } end
            function Entity(ent) return { state = { set = function(self, k, v) self[k] = v end } } end

            -- Mock RedM Frameworks (Feather, VORP, BCC-Utils, RSG-Core, RedEM:RP)
            -- Per-player state belongs to this one sandbox. A fresh getUser
            -- returns a snapshot so callers can check a transfer by reading again.
            local mockAccounts = {}
            local function mockAccount(src)
                local id = tostring(src)
                if not mockAccounts[id] then
                    mockAccounts[id] = { money=250.0, gold=5.0, items={} }
                end
                return mockAccounts[id]
            end
            local function mockCurrency(account,unit,amount,sign)
                local field = ({[0]='money',[1]='gold'})[unit]
                if not field or type(amount)~='number' or amount<0 or amount~=amount or amount==math.huge then return false end
                local nextAmount = account[field] + amount * sign
                if nextAmount<0 then return false end
                account[field] = nextAmount
                return true
            end
            local function mockInventory(src,item,qty,sign)
                if type(item)~='string' or item=='' or type(qty)~='number' or qty<=0 or qty%1~=0 then return false end
                local items = mockAccount(src).items
                local nextCount = (items[item] or 0) + qty * sign
                if nextCount<0 or nextCount>1000 then return false end
                items[item]=nextCount
                return true
            end
            local mockExports = {
                ['feather-sql'] = {
                    query = function(_, q, p) return MySQL.query.await(q, p) end,
                    single = function(_, q, p) return MySQL.single.await(q, p) end,
                    scalar = function(_, q, p) return MySQL.scalar.await(q, p) end,
                    insert = function(_, q, p) return MySQL.insert.await(q, p) end,
                    update = function(_, q, p) return MySQL.update.await(q, p) end,
                    execute = function(_, q, p) return MySQL.execute.await(q, p) end,
                },
                ['feather-core'] = {
                    AwaitReady = function() return { ok = true, value = true } end,
                    RequireSession = function(_, src) return { ok = true, value = { source = src or 1, characterId = 'char-scout-01' } } end,
                    GetAccountContext = function(_, src) return { ok = true, value = { accountId = 'acc-scout-01', source = src or 1 } } end,
                },
                ['feather-inventory'] = {
                    initiate = function() return {Items={
                        GrantItem=function() return {ok=true} end,
                        RemoveItemByName=function() return {ok=true} end
                    }} end
                },
                ['feather-economy'] = {
                    FindAccountsByOwner=function() return {ok=true,value={
                        {accountType='wallet',currency='dollars',status='open',accountId='mock-cash'},
                        {accountType='wallet',currency='gold',status='open',accountId='mock-gold'}
                    }} end,
                    GetSystemAccount=function() return {ok=true,value={accountId='mock-sink'}} end,
                    Transfer=function(_,req) return {ok=req.amount>0} end,
                    Issue=function(_,req) return {ok=req.amount>0} end,
                },
                ['rsg-inventory'] = {
                    AddItem=function() return true end, RemoveItem=function() return true end,
                },
                ['feather-menu'] = {
                    initiate = function()
                        return {
                            RegisterMenu = function(_, id)
                                return {
                                    RegisterPage = function(_, pid)
                                        return { RegisterElement = function() return { update = function() end, UnRegister = function() end } end }
                                    end,
                                    Open = function() print("[FeatherMenu] Opened menu " .. tostring(id)) end,
                                    Close = function() end,
                                }
                            end
                        }
                    end
                },
                ['vorp_core'] = {
                    GetCore = function()
                        return {
                            getUser = function(src)
                                local account=mockAccount(src)
                                return {
                                    getUsedCharacter = {
                                        charIdentifier = 42,
                                        identifier = 'steam:1100001scout',
                                        firstname = 'Arthur',
                                        lastname = 'Scout',
                                        job = 'sheriff',
                                        jobGrade = 2,
                                        money = account.money,
                                        gold = account.gold,
                                        addCurrency = function(curr, amt)
                                            print(string.format("[VORP] addCurrency(%d, %.2f)", curr, amt))
                                            return mockCurrency(account,curr,amt,1)
                                        end,
                                        removeCurrency = function(curr, amt)
                                            print(string.format("[VORP] removeCurrency(%d, %.2f)", curr, amt))
                                            return mockCurrency(account,curr,amt,-1)
                                        end,
                                    }
                                }
                            end,
                            NotifyLeft = function(src, title, msg) print("[VORP NotifyLeft] " .. tostring(title) .. ": " .. tostring(msg)) end,
                            NotifyTip = function(src, msg) print("[VORP NotifyTip] " .. tostring(msg)) end,
                            NotifyObjective = function(src, msg) print("[VORP NotifyObjective] " .. tostring(msg)) end,
                        }
                    end
                },
                ['vorp_inventory'] = {
                    addItem = function(_, src, item, qty)
                        print("[VORP Inv] addItem " .. tostring(item) .. " x" .. tostring(qty))
                        return mockInventory(src,item,qty,1)
                    end,
                    subItem = function(_, src, item, qty)
                        print("[VORP Inv] subItem " .. tostring(item) .. " x" .. tostring(qty))
                        return mockInventory(src,item,qty,-1)
                    end,
                    getItemCount = function(_,src,cb,item)
                        local count=mockAccount(src).items[item] or 0
                        if cb then cb(count) end
                        return count
                    end,
                    canCarryItem = function(_, src, item, qty, cb)
                        local ok=type(qty)=='number' and qty>0 and qty%1==0 and (mockAccount(src).items[item] or 0)+qty<=1000
                        if cb then cb(ok) end
                        return ok
                    end,
                    registerUsableItem = function(_, item, cb) print("[VORP Inv] registered usable item: " .. tostring(item)) end,
                },
                ['bcc-utils'] = {
                    initiate = function()
                        local prompts = {
                            SetupPromptGroup = function(_, group)
                                return {
                                    RegisterPrompt = function(_, text, key, enabled, visible, pulse, mode, options)
                                        local h = UiPromptRegisterBegin()
                                        UiPromptSetText(h,text)
                                        UiPromptSetControlAction(h,key)
                                        if mode=='click' then UiPromptSetStandardMode(h,true)
                                        else UiPromptSetHoldMode(h,(options and options.holdtime) or 1000) end
                                        UiPromptRegisterEnd(h)
                                        return {
                                            Prompt = h,
                                            HasCompleted = function()
                                                if mode=='click' then return UiPromptHasStandardModeCompleted(h,0) end
                                                return UiPromptHasHoldModeCompleted(h)
                                            end,
                                            DeletePrompt = function() UiPromptDelete(h) end,
                                            TogglePrompt = function(_,v) UiPromptSetVisible(h,v) end,
                                        }
                                    end,
                                    ShowGroup = function() end,
                                }
                            end
                        }
                        return {
                            Prompt = prompts,
                            Prompts = prompts,
                            Blips = {
                                SetBlip = function(_, name) return { Remove = function() end, AddRadius = function() end, Get = function() return 501 end } end,
                            },
                            RPC = {
                                Register = function(_, name, fn) print("[BCC RPC] Registered " .. tostring(name)) end,
                                Call = function(_, name, data, cb) print("[BCC RPC] Call " .. tostring(name)) if cb then cb({ ok = true }) end end,
                                CallAsync = function(_, name) print("[BCC RPC] CallAsync " .. tostring(name)) return { ok = true } end,
                            },
                            Objects = { Create = function() return { Remove = function() end } end },
                        }
                    end
                },
                ['rsg-core'] = {
                    GetCoreObject = function()
                        return {
                            Functions = {
                                GetPlayer = function(src)
                                    return {
                                        Functions = {RemoveMoney=function() return true end, AddMoney=function() return true end},
                                        PlayerData = {
                                            citizenid = 'SCOUT001',
                                            charinfo = { firstname = 'Arthur', lastname = 'Scout' },
                                            job = { name = 'vallaw', grade = { level = 1 } },
                                            money = { cash = 150, bank = 500 },
                                        }
                                    }
                                end,
                                Notify = function(src, msg) print("[RSG Notify] " .. tostring(msg)) end,
                                CreateCallback = function(name) print("[RSG Callback] Registered " .. tostring(name)) end,
                                TriggerCallback = function(name, cb) if cb then cb(true) end end,
                            }
                        }
                    end
                },
                ['redem_roleplay'] = {
                    RedEM = function()
                        return {
                            GetPlayer = function(src)
                                return { identifier = 'steam:1100001scout', charid = 1, money = 100, gold = 2 }
                            end
                        }
                    end
                }
            }

            exports = setmetatable(mockExports, {
                __call = function(_, name, fn) print("[Export] Registered export: " .. tostring(name)) end,
                __index = function(_, key)
                    return setmetatable({}, {
                        __index = function(_, fnName)
                            return function(...)
                                print(string.format("[Export Mock] exports['%s']:%s(...)", tostring(key), tostring(fnName)))
                                return { ok = true }
                            end
                        end
                    })
                end
            })
            "#,
        )
        .exec()?;

        Ok(())
    })();

    let build_resmon = |n_count: usize, e_count: usize, s_count: usize| -> SimResmonProfile {
        let waits = wait_samples.lock().unwrap().clone();
        let threads = *thread_count.lock().unwrap();
        let wait_zero_ticks = waits.iter().filter(|&&w| w <= 5).count();
        let min_wait_ms = waits.iter().copied().min().unwrap_or(1000);
        let avg_wait_ms = if waits.is_empty() {
            1000.0
        } else {
            waits.iter().map(|&w| w as f64).sum::<f64>() / waits.len() as f64
        };

        let mut est = 0.005 + (threads as f64) * 0.004 + (n_count as f64) * 0.003;
        if wait_zero_ticks > 0 {
            est += (wait_zero_ticks as f64) * 0.042 + (n_count as f64) * 0.011;
        } else if avg_wait_ms < 100.0 {
            est += 0.028;
        }
        est = (est * 1000.0).round() / 1000.0;

        let rating = if est <= 0.02 {
            "excellent"
        } else if est <= 0.06 {
            "good"
        } else if est <= 0.15 {
            "heavy"
        } else {
            "critical"
        }
        .to_string();

        let mut advice = Vec::new();
        if wait_zero_ticks > 0 {
            advice.push(format!(
                "{} loop {} every frame with Wait(0). Wait longer when the player is far away (for example Wait(1000)) and only use Wait(0) up close.",
                wait_zero_ticks,
                if wait_zero_ticks == 1 { "pass runs" } else { "passes run" }
            ));
        } else if threads > 0 {
            advice.push(format!(
                "Loops rest between passes (about {:.0} ms on average across {} {}), so this should cost almost nothing while idle.",
                avg_wait_ms,
                threads,
                if threads == 1 { "loop" } else { "loops" }
            ));
        } else {
            advice.push("No loops running in the background. This script only works when an event fires, which costs nothing while idle.".into());
        }
        if n_count > 0 {
            advice.push(format!(
                "Called {} game {}. Inside loops, store results such as PlayerPedId() and coordinates in a local instead of asking again each pass.",
                n_count,
                if n_count == 1 { "native" } else { "natives" }
            ));
        }
        if s_count > 0 {
            advice.push(format!(
                "Ran {} database {}. Use prepared queries and make sure the columns you search by are indexed.",
                s_count,
                if s_count == 1 { "query" } else { "queries" }
            ));
        }

        SimResmonProfile {
            estimated_ms: est,
            rating,
            thread_count: threads,
            wait_zero_ticks,
            min_wait_ms,
            avg_wait_ms: (avg_wait_ms * 10.0).round() / 10.0,
            native_calls: n_count,
            event_calls: e_count,
            sql_calls: s_count,
            advice,
        }
    };

    let lua = match (vm, setup_result) {
        (Ok(lua), Ok(())) => lua,
        (Err(err), _) | (_, Err(err)) => {
            let n_vec = natives.lock().unwrap().clone();
            let e_vec = events.lock().unwrap().clone();
            let s_vec = sql_queries.lock().unwrap().clone();
            let resmon = build_resmon(n_vec.len(), e_vec.len(), s_vec.len());
            return SimResult {
                evidence: None,
                frames: Vec::new(),
                ok: false,
                duration_ms: started.elapsed().as_millis() as u64,
                logs: logs.lock().unwrap().clone(),
                events: e_vec,
                natives: n_vec,
                sql_queries: s_vec,
                timeline: timeline.lock().unwrap().clone(),
                resmon,
                error: Some(format!("Simulator init error: {}", err)),
            };
        }
    };

    // Text mode only: a precompiled (binary) chunk is never accepted as a script.
    let mut evidence = None;
    let exec_res = if let Some(task) = task {
        let mut report = super::scenario::Evidence::default();
        let result = super::scenario::execute(&lua, task, &mut report);
        evidence = Some(report);
        result
    } else {
        lua.load(preprocess_cfx_backticks(source)).set_name(file_name).set_mode(ChunkMode::Text).exec()
    };

    // A blown budget wins over whatever the script itself reported: the hook and the output cap
    // raise ordinary Lua errors, which a script may have caught, replaced or swallowed entirely.
    let budget = SIM_BUDGET.get();
    let budget_error = if budget.time_exceeded {
        Some(format!(
            "Simulation stopped: the script was still running after {}, so it was cut off. \
             It most likely contains a loop that never ends (for example `while true do` without a Wait()).",
            describe_duration(limits.time_budget)
        ))
    } else if matches!(&exec_res, Err(e) if is_memory_error(e)) {
        Some(format!(
            "Simulation stopped: the script tried to use more than {} MB of memory.",
            limits.memory_bytes / (1024 * 1024)
        ))
    } else if budget.output_exceeded {
        Some(format!(
            "Simulation stopped: the script produced more than {} MB of output (prints, events, natives, SQL, waits).",
            limits.output_bytes / (1024 * 1024)
        ))
    } else {
        None
    };

    let (ok, error) = match (budget_error, exec_res) {
        (Some(msg), _) => {
            logs.lock().unwrap().push(SimLog {
                level: "error".into(),
                message: msg.clone(),
            });
            (false, Some(msg))
        }
        (None, Ok(())) => (true, None),
        (None, Err(e)) => {
            let msg = e.to_string();
            if task.is_none() && msg.contains("__SCOUT_SIM_LOOP_STOP__") {
                (true, None)
            } else {
                logs.lock().unwrap().push(SimLog {
                    level: "error".into(),
                    message: msg.clone(),
                });
                (false, Some(msg))
            }
        }
    };

    let mut tl = timeline.lock().unwrap().clone();
    tl.sort_by_key(|ev| ev.at_us);
    let n_vec = natives.lock().unwrap().clone();
    let e_vec = events.lock().unwrap().clone();
    let s_vec = sql_queries.lock().unwrap().clone();
    let resmon = build_resmon(n_vec.len(), e_vec.len(), s_vec.len());

    let result = SimResult {
        evidence,
        frames: Vec::new(),
        ok,
        duration_ms: started.elapsed().as_millis() as u64,
        logs: logs.lock().unwrap().clone(),
        events: e_vec,
        natives: n_vec,
        sql_queries: s_vec,
        timeline: tl,
        resmon,
        error,
    };
    result
}

fn format_lua_val(v: &Value) -> String {
    match v {
        Value::Nil => "nil".into(),
        Value::Boolean(b) => b.to_string(),
        Value::Integer(i) => i.to_string(),
        Value::Number(n) => format!("{}", n),
        Value::String(s) => s.to_string_lossy().to_string(),
        Value::Table(_) => "<table>".into(),
        Value::Function(_) => "<function>".into(),
        _ => "<userdata>".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_unicode_and_lua_strings_around_hash_expressions() {
        let source = r#"--[==[ `keep`
`this` ]==]
local note = [=[café `text`]=]
local msg = 'L\'épicerie `unchanged` 🐴'
print(`blip_store`, "Niñez") -- `skip`"#;
        assert_eq!(
            preprocess_cfx_backticks(source),
            source.replace("`blip_store`", "joaat(\"blip_store\")")
        );
        assert_eq!(preprocess_cfx_backticks("print('冰')"), "print('冰')");
    }

    #[test]
    fn simulates_redm_lua_with_backticks_frameworks_and_natives() {
        let code = r#"
local VORPcore = exports.vorp_core:GetCore()
local horse = `a_c_horse_arabian_white`
print('Horse hash:', horse)
local prompt = Citizen.InvokeNative(0x04F97DE45A519419)
local user = VORPcore.getUser(1)
user.getUsedCharacter.addCurrency(0, 50)
TriggerServerEvent('scout:testEvent', horse)
CreateThread(function()
    while true do
        local dist = #(GetEntityCoords(PlayerPedId()) - vector3(-365.4, 791.2, 116.1))
        Wait(1000)
    end
end)
"#;
        let res = run_headless_lua("scout_test", "client.lua", code, None);
        assert!(res.ok, "expected clean sim, got {:?}", res.error);
        assert_eq!(res.natives.len(), 1);
        assert_eq!(res.natives[0].hash, "0x04F97DE45A519419");
        assert!(res.events.iter().any(|e| e.name == "scout:testEvent"));
        assert!(res.logs.iter().any(|l| l.message.contains("Horse hash:")));
    }

    // ---- sandbox: dangerous standard library surface is gone ----

    /// Short wall-clock budget so the adversarial tests stay fast.
    const TEST_TIME_BUDGET: Duration = Duration::from_millis(200);
    /// How long after the budget a cut-off script may take to return before the test fails.
    /// Generous on purpose: tests run in parallel, often next to other cargo jobs.
    const TEST_RETURN_SLACK: Duration = Duration::from_millis(1800);

    #[test]
    fn hard_stop_returns_when_a_single_builtin_call_never_ends() {
        // One pattern match that backtracks for far longer than the budget: the instruction
        // hook never gets a chance to fire, so only the outer clock can end the wait.
        let limits = SimLimits { time_budget: Duration::from_millis(200), ..SimLimits::DEFAULT };
        let started = Instant::now();
        let res = run_with_hard_stop(
            "hard_stop",
            "client.lua",
            "local s = string.rep('a', 150) string.find(s, '.-.-.-.-.-b')",
            None,
            limits,
            Duration::from_millis(300),
        );
        assert!(started.elapsed() < Duration::from_secs(3), "waited {:?}", started.elapsed());
        assert!(!res.ok);
        let err = res.error.unwrap_or_default();
        assert!(err.contains("single built-in call"), "{err:?}");
        assert_eq!(res.logs.last().map(|l| l.level.as_str()), Some("error"));
    }

    #[test]
    fn hard_stop_passes_ordinary_results_through() {
        let res = run_with_hard_stop(
            "hard_stop_ok",
            "client.lua",
            "print('hello')",
            None,
            SimLimits::DEFAULT,
            SIM_HARD_STOP_GRACE,
        );
        assert!(res.ok, "{:?}", res.error);
        assert!(res.logs.iter().any(|l| l.message.contains("hello")));
    }

    fn test_limits() -> SimLimits {
        SimLimits {
            time_budget: TEST_TIME_BUDGET,
            ..SimLimits::DEFAULT
        }
    }

    /// Runs a script with the production limits and expects a clean run.
    fn assert_sim_ok(code: &str) -> SimResult {
        let res = run_headless_lua("scout_test", "test.lua", code, None);
        assert!(res.ok, "expected clean sim, got {:?}", res.error);
        res
    }

    /// Runs a script with the production limits and expects it to fail with `needle` in the error.
    fn assert_sim_fails_with(code: &str, needle: &str) {
        let res = run_headless_lua("scout_test", "test.lua", code, None);
        let err = res.error.unwrap_or_default();
        assert!(!res.ok, "script unexpectedly succeeded");
        assert!(err.contains(needle), "expected {needle:?} in error, got {err:?}");
    }

    #[test]
    fn sandbox_os_execute_is_unavailable() {
        assert_sim_ok("assert(os.execute == nil, 'os.execute is reachable')");
        assert_sim_fails_with("os.execute('echo scout-sandbox-escape')", "attempt to call a nil value");
    }

    #[test]
    fn sandbox_os_exposes_only_time_clock_date_difftime() {
        assert_sim_ok(
            r#"
local names = {}
for name in pairs(os) do names[#names + 1] = name end
table.sort(names)
assert(table.concat(names, ",") == "clock,date,difftime,time", "os contains: " .. table.concat(names, ","))
for _, name in ipairs({ "execute", "exit", "getenv", "remove", "rename", "setlocale", "tmpname" }) do
    assert(rawget(os, name) == nil, "os." .. name .. " is reachable")
end
"#,
        );
    }

    #[test]
    fn sandbox_os_time_clock_date_difftime_still_work() {
        assert_sim_ok(
            r#"
local now = os.time()
assert(math.type(now) == "integer" and now > 1700000000, "os.time() returned " .. tostring(now))
assert(os.time({ year = 2024, month = 1, day = 1, hour = 12 }) > 1700000000)
local cpu = os.clock()
assert(type(cpu) == "number" and cpu >= 0, "os.clock() returned " .. tostring(cpu))
assert(#os.date("%Y-%m-%d") == 10)
assert(type(os.date("*t").year) == "number")
assert(os.difftime(now + 5, now) == 5)
"#,
        );
    }

    #[test]
    fn sandbox_io_is_unavailable() {
        assert_sim_ok("assert(io == nil, 'io is reachable')");
        assert_sim_fails_with("local f = io.open('scout-sandbox-escape.txt', 'w')", "attempt to index a nil value");
    }

    #[test]
    fn sandbox_package_and_debug_are_unavailable() {
        assert_sim_ok("assert(package == nil, 'package is reachable') assert(debug == nil, 'debug is reachable')");
    }

    #[test]
    fn sandbox_require_os_is_unavailable() {
        assert_sim_ok(
            r#"
for _, name in ipairs({ "os", "io", "package", "debug", "string", "scout_missing_module" }) do
    local ok, result = pcall(require, name)
    assert(not ok, "require('" .. name .. "') returned a module")
    assert(tostring(result):find("not available in the Scout simulator", 1, true), tostring(result))
end
"#,
        );
        assert_sim_fails_with("local real_os = require('os') real_os.execute('echo hi')", "require('os') is not available in the Scout simulator");
    }

    #[test]
    fn sandbox_dofile_is_unavailable() {
        assert_sim_ok("assert(dofile == nil, 'dofile is reachable')");
        assert_sim_fails_with("dofile('C:/Windows/win.ini')", "attempt to call a nil value");
    }

    #[test]
    fn sandbox_loadfile_is_unavailable() {
        assert_sim_ok("assert(loadfile == nil, 'loadfile is reachable')");
        assert_sim_fails_with("loadfile('C:/Windows/win.ini')", "attempt to call a nil value");
    }

    #[test]
    fn sandbox_load_runs_text_chunks_but_rejects_bytecode() {
        assert_sim_ok(
            r#"
assert(load("return 1 + 1")() == 2)
assert(load("return x", "chunk", "t", { x = 7 })() == 7)
assert(load(function() return nil end) ~= nil)

local bytecode = string.dump(function() return 42 end)
for _, mode in ipairs({ "b", "bt", "t" }) do
    local fn, err = load(bytecode, "bc", mode)
    assert(fn == nil, "bytecode was loaded with mode " .. mode)
    assert(tostring(err):find("binary chunk", 1, true), tostring(err))
end
assert(load(bytecode) == nil, "bytecode was loaded with the default mode")
"#,
        );
    }

    #[test]
    fn sandbox_gc_finalizers_never_run() {
        // `__gc` handlers run with hooks disabled, so they must never be scheduled at all.
        assert_sim_ok(
            r#"
local ran = false
local mt = { __gc = function() ran = true end }
local obj = setmetatable({}, mt)
assert(getmetatable(obj) == mt and type(mt.__gc) == "function", "script must still see its own __gc")
obj = nil
setmetatable({}, { __gc = function() ran = true end })
collectgarbage()
collectgarbage()
assert(ran == false, "a __gc finalizer ran")
"#,
        );
    }

    #[test]
    fn sandbox_leaves_ordinary_scripts_alone() {
        let res = assert_sim_ok(
            r##"
-- pcall / error still behave normally
local ok, err = pcall(error, "boom")
assert(not ok and err == "boom")
-- a long but finite loop is not cut off
local sum = 0
for i = 1, 1000000 do sum = sum + i end
assert(sum == 500000500000)
-- coroutines work
local gen = coroutine.wrap(function() for i = 1, 3 do coroutine.yield(i) end end)
assert(gen() == 1 and gen() == 2 and gen() == 3)
-- metatables work
local point = setmetatable({}, { __index = function(_, key) return key .. "!" end })
assert(point.x == "x!")
assert(select("#", setmetatable({}, nil)) == 1)
-- string / table / math / utf8 are present
assert(("abc"):upper() == "ABC" and table.concat({ 1, 2 }, "-") == "1-2" and math.max(1, 2) == 2 and utf8.char(72) == "H")
print("done")
"##,
        );
        assert!(res.logs.iter().any(|l| l.level == "print" && l.message == "done"));
    }

    #[test]
    fn sandbox_xpcall_and_coroutines_keep_their_behaviour() {
        assert_sim_ok(
            r#"
-- xpcall: handler result, extra arguments, pass-through of values, argument check
local ok, msg = xpcall(function() error("boom", 0) end, function(e) return "handled: " .. e end)
assert(ok == false and msg == "handled: boom")
local a, b, c = xpcall(function(x, y) return x + y, "second" end, print, 2, 3)
assert(a == true and b == 5 and c == "second")
local ok2, e2 = xpcall(function() error({ code = 7 }) end, function(e) return e end)
assert(ok2 == false and e2.code == 7)
assert(not pcall(xpcall, function() end))
local ok3, e3 = xpcall(function() error("inner", 0) end, function() error("handler failed", 0) end)
assert(ok3 == false and e3 ~= nil)

-- coroutines: yield / resume values, error values, status, argument check
local co = coroutine.create(function(first)
    local second = coroutine.yield(first + 1)
    error({ code = second })
end)
local r1, v1 = coroutine.resume(co, 1)
assert(r1 == true and v1 == 2 and coroutine.status(co) == "suspended")
local r2, v2 = coroutine.resume(co, 9)
assert(r2 == false and v2.code == 9 and coroutine.status(co) == "dead")
local r3, v3 = pcall(coroutine.wrap(function() error("wrapped", 0) end))
assert(r3 == false and tostring(v3):find("wrapped", 1, true))
assert(not pcall(coroutine.create, 42))
local inside
coroutine.wrap(function() inside = coroutine.isyieldable() and select(2, coroutine.running()) == false end)()
assert(inside == true)

-- to-be-closed variables are still closed, on normal exit and on error
local closed = 0
local function closer() return setmetatable({}, { __close = function() closed = closed + 1 end }) end
do local guard <close> = closer() end
pcall(coroutine.wrap(function() local guard <close> = closer() error("x") end))
assert(closed == 2, "closed " .. closed .. " time(s)")
"#,
        );
    }

    // ---- budgets: adversarial scripts are cut off ----

    /// Runs a simulation on its own thread and fails the test if no result arrives within
    /// `patience`, so a script that defeats the budget fails one test instead of hanging the run.
    fn run_or_fail_if_hung(label: &str, code: &str, limits: SimLimits, patience: Duration) -> SimResult {
        let (tx, rx) = std::sync::mpsc::channel();
        let source = code.to_string();
        std::thread::spawn(move || {
            let _ = tx.send(run_headless_lua_with_limits("scout_test", "test.lua", &source, None, limits, None));
        });
        match rx.recv_timeout(patience) {
            Ok(res) => res,
            Err(_) => panic!("{label}: the simulation hung or crashed (no result after {patience:?})"),
        }
    }

    /// Runs `code` under the short test budget and asserts it was cut off by the wall-clock budget
    /// soon after that budget ran out. Returns how long the run took.
    fn assert_stopped_by_time_budget(label: &str, code: &str) -> Duration {
        let t0 = Instant::now();
        let res = run_or_fail_if_hung(label, code, test_limits(), TEST_TIME_BUDGET + TEST_RETURN_SLACK);
        let elapsed = t0.elapsed();
        eprintln!(
            "[sim-budget] {label}: returned after {} ms (budget {} ms)",
            elapsed.as_millis(),
            TEST_TIME_BUDGET.as_millis()
        );
        assert!(!res.ok, "{label}: script was not stopped");
        let err = res.error.clone().unwrap_or_default();
        assert!(
            err.starts_with("Simulation stopped: the script was still running after 200 ms"),
            "{label}: unexpected error {err:?}"
        );
        let last = res.logs.last().expect("budget error must be logged");
        assert!(last.level == "error" && last.message == err, "{label}: budget error missing from logs");
        assert!(elapsed >= TEST_TIME_BUDGET, "{label}: stopped before the budget ran out");
        assert!(
            elapsed < TEST_TIME_BUDGET + TEST_RETURN_SLACK,
            "{label}: took {elapsed:?} to stop"
        );
        elapsed
    }

    #[test]
    fn budget_stops_plain_infinite_loop() {
        assert_stopped_by_time_budget("plain loop", "while true do end");
    }

    #[test]
    fn budget_stops_loop_of_empty_pcalls() {
        assert_stopped_by_time_budget("empty pcalls", "while true do pcall(function() end) end");
    }

    #[test]
    fn budget_stops_infinite_loop_inside_pcall_inside_loop() {
        assert_stopped_by_time_budget(
            "pcall(inner loop)",
            "while true do pcall(function() while true do end end) end",
        );
    }

    #[test]
    fn budget_stops_loop_of_pcall_wait() {
        assert_stopped_by_time_budget("pcall(Wait, 0)", "while true do pcall(Wait, 0) end");
    }

    #[test]
    fn budget_stops_nested_pcall_and_error_handler_loops() {
        assert_stopped_by_time_budget(
            "nested pcall",
            "pcall(function() while true do pcall(function() while true do pcall(function() while true do end end) end end) end end) while true do end",
        );
        assert_stopped_by_time_budget(
            "goto loop",
            "::top:: pcall(function() ::again:: goto again end) goto top",
        );
    }

    // Lua switches hooks off on a thread between a hook raising and a protected call catching it.
    // The next three tests cover every way script code could otherwise run in that window.

    #[test]
    fn budget_stops_loops_in_xpcall_message_handlers() {
        assert_stopped_by_time_budget(
            "xpcall handler after budget error",
            "xpcall(function() while true do end end, function() while true do end end)",
        );
        assert_stopped_by_time_budget(
            "xpcall handler after script error",
            "while true do xpcall(function() error('x') end, function() while true do end end) end",
        );
        assert_stopped_by_time_budget(
            "nested xpcall handlers",
            "xpcall(function() xpcall(function() while true do end end, function() while true do end end) end, function() while true do end end)",
        );
    }

    #[test]
    fn budget_stops_loops_in_close_handlers() {
        const CLOSER: &str = "local function closer() return setmetatable({}, { __close = function() while true do end end }) end ";
        let run = |label: &str, body: &str| assert_stopped_by_time_budget(label, &format!("{CLOSER}{body}"));
        run("__close on main thread", "do local guard <close> = closer() while true do end end");
        run(
            "__close in generic for",
            "for _ in function() return 1 end, nil, nil, closer() do end",
        );
        run(
            "__close in coroutine.wrap",
            "coroutine.wrap(function() local guard <close> = closer() while true do end end)()",
        );
        run(
            "__close via coroutine.close",
            "local co = coroutine.create(function() local guard <close> = closer() while true do end end) coroutine.resume(co) coroutine.close(co) while true do end",
        );
        run(
            "__close in coroutine, error from non-yieldable call",
            "coroutine.wrap(function() local guard <close> = closer() table.sort({ 3, 2, 1 }, function() while true do end end) end)()",
        );
        run(
            "__close in suspended coroutine",
            "local co = coroutine.create(function() local guard <close> = closer() coroutine.yield() end) coroutine.resume(co) while true do pcall(coroutine.close, co) end",
        );
    }

    #[test]
    fn budget_stops_loops_in_tostring_metamethods() {
        assert_stopped_by_time_budget(
            "__tostring on the string metatable",
            "getmetatable('').__tostring = function() while true do end end while true do end",
        );
        assert_stopped_by_time_budget(
            "__tostring on an error object",
            "error(setmetatable({}, { __tostring = function() while true do end end }))",
        );
    }

    #[test]
    fn budget_stops_infinite_loops_inside_coroutines() {
        assert_stopped_by_time_budget(
            "coroutine.wrap",
            "coroutine.wrap(function() while true do end end)()",
        );
        assert_stopped_by_time_budget(
            "coroutine.resume in loop",
            "while true do coroutine.resume(coroutine.create(function() while true do end end)) end",
        );
        assert_stopped_by_time_budget(
            "nested coroutines",
            "while true do pcall(coroutine.wrap(function() coroutine.wrap(function() while true do pcall(function() while true do end end) end end)() end)) end",
        );
    }

    #[test]
    fn budget_stops_create_thread_and_callback_loops() {
        assert_stopped_by_time_budget(
            "CreateThread without Wait",
            "CreateThread(function() while true do end end)",
        );
        assert_stopped_by_time_budget(
            "sort comparator loop",
            "while true do pcall(table.sort, { 3, 2, 1 }, function() while true do end end) end",
        );
    }

    #[test]
    fn budget_stops_unbounded_memory_growth() {
        let t0 = Instant::now();
        let res = run_or_fail_if_hung(
            "memory growth",
            "local t = {} while true do t[#t+1] = string.rep('x', 1024*1024) end",
            SimLimits::DEFAULT,
            SIM_TIME_BUDGET + TEST_RETURN_SLACK,
        );
        let elapsed = t0.elapsed();
        eprintln!("[sim-budget] memory growth: returned after {} ms", elapsed.as_millis());
        assert!(!res.ok);
        let err = res.error.clone().unwrap_or_default();
        assert_eq!(err, "Simulation stopped: the script tried to use more than 128 MB of memory.");
        let last = res.logs.last().expect("budget error must be logged");
        assert!(last.level == "error" && last.message == err);
        assert!(elapsed < SIM_TIME_BUDGET, "took {elapsed:?} to hit the memory limit");
    }

    #[test]
    fn budget_stops_memory_growth_hidden_behind_pcall() {
        // Out-of-memory errors are swallowed by the pcall, so this one ends on the time budget
        // while the heap sits at its limit.
        assert_stopped_by_time_budget(
            "pcall(memory growth)",
            "local t = {} while true do pcall(function() t[#t+1] = string.rep('x', 1024*1024) end) end",
        );
    }

    #[test]
    fn budget_caps_output_recorded_on_the_host() {
        let limits = SimLimits {
            output_bytes: 256 * 1024,
            ..SimLimits::DEFAULT
        };
        let recorded = |res: &SimResult| -> usize { res.logs.iter().map(|l| l.message.len()).sum() };

        // Uncaught: the run ends with the output error.
        let patience = SIM_TIME_BUDGET + TEST_RETURN_SLACK;
        let res = run_or_fail_if_hung(
            "print flood",
            "while true do print(string.rep('x', 1024)) end",
            limits,
            patience,
        );
        assert!(!res.ok);
        let err = res.error.clone().unwrap_or_default();
        assert!(err.starts_with("Simulation stopped: the script produced more than"), "{err:?}");
        assert!(recorded(&res) <= limits.output_bytes + err.len());

        // Swallowed by pcall: recording stops at the cap and the time budget ends the run.
        let limits = SimLimits {
            time_budget: TEST_TIME_BUDGET,
            ..limits
        };
        let res = run_or_fail_if_hung(
            "swallowed output errors",
            "while true do pcall(print, string.rep('x', 1024)) pcall(TriggerEvent, 'e', 'payload') pcall(Wait, 0) end",
            limits,
            patience,
        );
        assert!(!res.ok);
        let err = res.error.clone().unwrap_or_default();
        assert!(err.starts_with("Simulation stopped: the script was still running after"), "{err:?}");
        assert!(recorded(&res) <= limits.output_bytes + err.len());
        assert!(res.timeline.len() * SIM_OUTPUT_ENTRY_OVERHEAD <= limits.output_bytes);

        // A script that swallows the output error and then finishes is still reported as failed.
        let res = run_or_fail_if_hung(
            "swallowed output errors, finite script",
            "for i = 1, 1000 do pcall(print, string.rep('x', 1024)) end",
            limits,
            patience,
        );
        assert!(!res.ok);
        let err = res.error.unwrap_or_default();
        assert!(err.starts_with("Simulation stopped: the script produced more than"), "{err:?}");
    }

    #[test]
    #[ignore = "runs for the full production time budget (3 s)"]
    fn budget_default_time_limit_stops_infinite_loop() {
        let t0 = Instant::now();
        let res = run_or_fail_if_hung(
            "production budget",
            "while true do pcall(function() while true do end end) end",
            SimLimits::DEFAULT,
            SIM_TIME_BUDGET + TEST_RETURN_SLACK,
        );
        let elapsed = t0.elapsed();
        eprintln!("[sim-budget] production budget: returned after {} ms", elapsed.as_millis());
        assert!(!res.ok);
        let err = res.error.unwrap_or_default();
        assert!(err.starts_with("Simulation stopped: the script was still running after 3 seconds"), "{err:?}");
        assert!(elapsed >= SIM_TIME_BUDGET && elapsed < SIM_TIME_BUDGET + TEST_RETURN_SLACK, "took {elapsed:?}");
    }
}
