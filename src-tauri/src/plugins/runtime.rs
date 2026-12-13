//! One fresh Lua VM per activation, command or event. Even expensive library calls
//! run in a disposable worker with a deadline enforced by the parent process.
use super::{
    context::{self, ContextData},
    package::{self, Package},
};
use anyhow::{ensure, Context, Result};
use mlua::{Function, HookTriggers, Lua, LuaOptions, LuaSerdeExt, StdLib, Table, VmState};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

const MAX_INPUT: u64 = 16 * 1024 * 1024;
const MAX_OUTPUT: u64 = 2 * 1024 * 1024;
const MAX_EDITS: usize = 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(3);
pub type Storage = BTreeMap<String, String>;
type Output = Rc<RefCell<Effects>>;

#[derive(Deserialize, Serialize)]
pub struct Request {
    pub package: Package,
    pub ctx: ContextData,
    pub files: BTreeMap<String, String>,
    pub storage: Storage,
}
#[derive(Deserialize, Serialize, Default, Debug)]
pub struct Effects {
    pub notifications: Vec<String>,
    pub panel: Option<Panel>,
    pub diagnostics: Vec<Issue>,
    pub edits: BTreeMap<String, String>,
    pub storage: Storage,
}
#[derive(Deserialize, Serialize, Debug)]
pub struct Panel {
    pub title: String,
    pub body: String,
}
#[derive(Deserialize, Serialize, Debug)]
pub struct Issue {
    pub line: u32,
    pub severity: String,
    pub message: String,
}

fn check(ok: bool, msg: &str) -> mlua::Result<()> {
    if !ok {
        return Err(mlua::Error::runtime(msg));
    }
    Ok(())
}

fn bindings(lua: &Lua, req: &Request, output: &Output) -> mlua::Result<()> {
    let m = &req.package.manifest;
    let api = lua.create_table()?;
    api.set("api", package::API)?;
    let out = output.clone();
    api.set(
        "notify",
        lua.create_function(move |_, s: String| {
            let mut out = out.borrow_mut();
            check(
                out.notifications.len() < 4 && package::plain(&s, 500),
                "Expected up to four short notifications.",
            )?;
            out.notifications.push(s);
            Ok(())
        })?,
    )?;
    if m.has("panel") {
        let out = output.clone();
        api.set(
            "panel",
            lua.create_function(move |_, (title, body): (String, String)| {
                check(
                    package::plain(&title, 100) && body.len() <= 12000,
                    "Panel text too long.",
                )?;
                out.borrow_mut().panel = Some(Panel { title, body });
                Ok(())
            })?,
        )?;
    }
    if m.has("storage") {
        let out = output.clone();
        api.set(
            "get",
            lua.create_function(move |_, key: String| Ok(out.borrow().storage.get(&key).cloned()))?,
        )?;
        let out = output.clone();
        api.set(
            "set",
            lua.create_function(move |_, (key, value): (String, Option<String>)| {
                check(package::key(&key), "Use a lowercase storage key.")?;
                let mut out = out.borrow_mut();
                if let Some(value) = value {
                    let size = out
                        .storage
                        .iter()
                        .filter(|(k, _)| *k != &key)
                        .map(|(_, v)| v.len())
                        .sum::<usize>();
                    check(
                        (out.storage.len() < 64 || out.storage.contains_key(&key))
                            && size + value.len() <= 32768,
                        "Storage limit reached.",
                    )?;
                    out.storage.insert(key, value);
                } else {
                    out.storage.remove(&key);
                }
                Ok(())
            })?,
        )?;
    }
    if m.has("diagnostics") {
        let out = output.clone();
        let lines = req
            .ctx
            .editor
            .as_ref()
            .map(|e| e.content.split('\n').count())
            .unwrap_or(0);
        api.set(
            "diagnostic",
            lua.create_function(move |_, (line, severity, message): (u32, String, String)| {
                check(
                    line > 0
                        && line as usize <= lines
                        && matches!(severity.as_str(), "error" | "warning" | "info")
                        && package::plain(&message, 500),
                    "Invalid editor diagnostic.",
                )?;
                let mut out = out.borrow_mut();
                check(out.diagnostics.len() < 80, "At most 80 diagnostics.")?;
                out.diagnostics.push(Issue {
                    line,
                    severity,
                    message,
                });
                Ok(())
            })?,
        )?;
    }
    if m.has("workspace.read") && req.ctx.event == "command" {
        let files = req.files.clone();
        let names: Vec<String> = files.keys().cloned().collect();
        api.set(
            "files",
            lua.create_function(move |lua, ()| lua.create_sequence_from(names.iter().cloned()))?,
        )?;
        api.set(
            "read",
            lua.create_function(move |_, path: String| Ok(files.get(&path).cloned()))?,
        )?;
    }
    if m.has("changes.propose") && req.ctx.event == "command" {
        let out = output.clone();
        let can_create = m.has("workspace.read");
        let editor = req.ctx.editor.as_ref().map(|e| e.path.clone());
        api.set(
            "propose",
            lua.create_function(move |_, (path, contents): (String, String)| {
                check(
                    context::eligible(&path) && (can_create || editor.as_ref() == Some(&path)),
                    "Choose an allowed source file.",
                )?;
                let mut out = out.borrow_mut();
                let size: usize = out
                    .edits
                    .iter()
                    .filter(|(k, _)| *k != &path)
                    .map(|(_, v)| v.len())
                    .sum();
                check(
                    (out.edits.len() < 16 || out.edits.contains_key(&path))
                        && contents.len() <= context::FILE_LIMIT
                        && size + contents.len() <= MAX_EDITS,
                    "Proposed edits exceed the limit.",
                )?;
                out.edits.insert(path, contents);
                Ok(())
            })?,
        )?;
    }
    lua.globals().set("scout", api)
}

fn execute(req: Request) -> mlua::Result<Effects> {
    let lua = Lua::new_with(
        StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8,
        LuaOptions::new(),
    )?;
    lua.set_memory_limit(16 * 1024 * 1024)?;
    for name in [
        "print",
        "warn",
        "dofile",
        "loadfile",
        "load",
        "collectgarbage",
        "getmetatable",
        "setmetatable",
        "require",
        "package",
        "io",
        "os",
        "debug",
        "coroutine",
        "pcall",
        "xpcall",
    ] {
        lua.globals().set(name, mlua::Value::Nil)?;
    }
    lua.globals()
        .get::<Table>("string")?
        .set("dump", mlua::Value::Nil)?;
    let count = Cell::new(0);
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(10000),
        move |_, _| {
            count.set(count.get() + 1);
            check(count.get() <= 500, "Plugin instruction limit reached.")?;
            Ok(VmState::Continue)
        },
    );
    let output = Rc::new(RefCell::new(Effects {
        storage: req.storage.clone(),
        ..Default::default()
    }));
    bindings(&lua, &req, &output)?;
    let module: Table = lua
        .load(&req.package.main)
        .set_name("main.lua")
        .set_mode(mlua::ChunkMode::Text)
        .eval()?;
    let commands = module.get::<Option<Table>>("commands")?;
    for cmd in &req.package.manifest.commands {
        check(
            commands
                .as_ref()
                .is_some_and(|t| t.get::<Function>(cmd.id.as_str()).is_ok()),
            "The plugin must export all declared commands.",
        )?;
    }
    for event in &req.package.manifest.events {
        check(
            module.get::<Function>(event.as_str()).is_ok(),
            "The plugin must export all declared event handlers.",
        )?;
    }
    let handler = if let Some(ref name) = req.ctx.command {
        Some(
            commands
                .ok_or_else(|| mlua::Error::runtime("Missing commands."))?
                .get::<Function>(name.as_str())?,
        )
    } else {
        module.get::<Option<Function>>(req.ctx.event.as_str())?
    };
    if let Some(callback) = handler {
        let ctx = lua.to_value_with(
            &req.ctx,
            mlua::SerializeOptions::new().serialize_none_to_null(false),
        )?;
        callback.call::<()>(ctx)?;
    }
    let result = output.take();
    Ok(result)
}

pub fn worker_main() {
    let mut data = Vec::new();
    let result = (|| -> Result<Effects, String> {
        std::io::stdin()
            .take(MAX_INPUT + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 > MAX_INPUT {
            return Err("Request too large.".into());
        }
        let req: Request =
            serde_json::from_slice(&data).map_err(|_| "Invalid plugin request.".to_string())?;
        req.package.manifest.validate().map_err(|e| e.to_string())?;
        execute(req).map_err(|e| e.to_string().chars().take(1200).collect())
    })();
    if let Ok(serialized) = serde_json::to_vec(&result) {
        if serialized.len() as u64 <= MAX_OUTPUT {
            let _ = std::io::stdout().write_all(&serialized);
        }
    }
}

pub fn run(exe: &Path, request: Request) -> Result<Effects> {
    let input = serde_json::to_vec(&request)?;
    ensure!(
        input.len() as u64 <= MAX_INPUT,
        "Workspace snapshot too large."
    );
    let mut command = Command::new(exe);
    command
        .arg("--scout-plugin-worker")
        .env_clear()
        .current_dir(exe.parent().context("Missing worker folder")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
        if let Some(system) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", system);
        }
    }
    let mut child = command
        .spawn()
        .context("Could not start the Scout plugin worker.")?;
    crate::procguard::tie_to_app_lifetime(&child);
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let writer = thread::spawn(move || stdin.write_all(&input));
    let reader = thread::spawn(move || {
        let mut data = Vec::new();
        stdout
            .take(MAX_OUTPUT + 1)
            .read_to_end(&mut data)
            .map(|_| data)
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < TIMEOUT => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let sent = writer.join().ok();
    let result = reader.join().ok();
    ensure!(
        status
            .context("Plugin timed out and was stopped.")?
            .success(),
        "The isolated plugin worker stopped unexpectedly."
    );
    sent.context("Worker input failed.")??;
    let data = result.context("Worker output failed.")??;
    ensure!(
        data.len() as u64 <= MAX_OUTPUT,
        "Plugin output exceeded the limit."
    );
    serde_json::from_slice::<Result<Effects, String>>(&data)
        .context("Invalid plugin result.")?
        .map_err(anyhow::Error::msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn request(lua: &str, permissions: &[&str]) -> Request {
        let package=Package::parse(&json!({"manifest":{"api":1,"id":"test.tools","name":"Tools","version":"1.0.0","description":"Test","permissions":permissions},"main":lua}).to_string()).unwrap();
        Request {
            package,
            ctx: ContextData {
                event: "activate".into(),
                ..Default::default()
            },
            files: Default::default(),
            storage: Default::default(),
        }
    }
    #[test]
    fn rejects_ambient_access_and_stops_infinite_scripts() {
        let clean="assert(not io and not os and not require and not package and not debug and not load and not dofile and not loadfile and not scout.read and not scout.propose and not scout.panel); return {}";
        execute(request(clean, &[])).unwrap();
        assert!(execute(request("while true do end", &[]))
            .unwrap_err()
            .to_string()
            .contains("instruction limit"));
        assert!(execute(request("string.rep('x', 30000000);return {}", &[])).is_err());
    }
    #[test]
    fn output_is_limited_and_permissions_are_checked() {
        assert!(execute(request("scout.panel('x','y');return {}", &[])).is_err());
        assert!(execute(request(
            "scout.set('data',string.rep('a',33000)); return {}",
            &["storage"]
        ))
        .is_err());
        assert!(execute(request(
            "scout.propose('x.lua','x'); return {}",
            &["changes.propose", "workspace.read"]
        ))
        .is_err());
        let r=execute(request("return {activate=function(ctx) scout.set('count','1');scout.panel(ctx.event,'enabled') end}",&["storage","panel"])).unwrap();
        assert_eq!(r.storage["count"], "1");
        assert_eq!(r.panel.unwrap().title, "activate");
    }
}
