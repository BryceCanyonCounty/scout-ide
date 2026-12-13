//! On-demand LuaLS client. The process belongs to the current workspace, never the agent.
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        mpsc::{channel, Receiver},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{State, Url};

#[derive(Default)]
pub struct Language(Mutex<Option<Server>>);

struct Server {
    root: PathBuf,
    _scratch: tempfile::TempDir,
    child: Child,
    stdin: ChildStdin,
    messages: Receiver<Value>,
    sequence: i64,
    opened: HashSet<String>,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn uri(path: &Path) -> Result<String> {
    let plain = path.to_string_lossy();
    Url::from_file_path(plain.trim_start_matches(r"\\?\"))
        .map(String::from)
        .map_err(|_| anyhow!("Invalid file URI"))
}

fn read_message(reader: &mut impl BufRead) -> Result<Value> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            bail!("LuaLS disconnected");
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            len = Some(v.trim().parse::<usize>()?);
        }
    }
    let n = len.context("Missing Content-Length")?;
    if n > 32 * 1024 * 1024 {
        bail!("LuaLS response too large");
    }
    let mut body = vec![0; n];
    reader.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

fn extension_server(name: &str) -> Option<PathBuf> {
    let folder = dirs::home_dir()?.join(".vscode/extensions");
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let folder = entry.file_name().to_str()?.to_owned();
            let v = folder.strip_prefix("sumneko.lua-")?.split('-').next()?;
            let version = v
                .split('.')
                .map(str::parse::<usize>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            let exe = entry.path().join("server/bin").join(name);
            exe.is_file().then_some((version, exe))
        })
        .max()
        .map(|(_, path)| path)
}

impl Server {
    fn open(root: PathBuf) -> Result<Self> {
        let name = if cfg!(windows) {
            "lua-language-server.exe"
        } else {
            "lua-language-server"
        };
        let exe = std::env::var_os("SCOUT_LUA_LS").map(PathBuf::from)
            .or_else(||std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|d| d.is_absolute()).map(|d|d.join(name)).find(|p| p.is_file()))
            .or_else(||extension_server(name))
            .context("Install Lua Language Server on PATH or set SCOUT_LUA_LS to its full executable path and restart Scout.")?;
        if !exe.is_absolute() || exe.canonicalize()?.starts_with(&root) {
            bail!("Use an installed Lua Language Server outside this workspace.");
        }
        let scratch = tempfile::tempdir()?;
        let mut command = Command::new(&exe);
        command.arg(format!(
            "--logpath={}",
            scratch.path().join("log").display()
        ));
        command.arg(format!(
            "--metapath={}",
            scratch.path().join("meta").display()
        ));
        command.current_dir(exe.parent().context("Invalid LuaLS install path")?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().context("Missing LuaLS input")?;
        let mut reader = BufReader::new(child.stdout.take().context("Missing LuaLS output")?);
        let (tx, messages) = channel();
        std::thread::spawn(move || {
            while let Ok(msg) = read_message(&mut reader) {
                if msg.get("id").is_some() && tx.send(msg).is_err() {
                    break;
                }
            }
        });
        let root_uri = uri(&root)?;
        let mut server = Self {
            root,
            child,
            stdin,
            messages,
            _scratch: scratch,
            sequence: 0,
            opened: HashSet::new(),
        };
        server.request("initialize",json!({"processId":std::process::id(),"rootUri":root_uri,
            "workspaceFolders":[{"uri":root_uri,"name":"Scout"}],
            "capabilities":{"workspace":{"workspaceEdit":{"documentChanges":false}},"general":{"positionEncodings":["utf-16"]}}}))?;
        server.send(json!({"method":"initialized","params":{}}))?;
        server.send(json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"Lua":{"runtime":{"version":"Lua 5.4"},"workspace":{"checkThirdParty":false},"telemetry":{"enable":false}}}}}))?;
        Ok(server)
    }
    fn send(&mut self, mut msg: Value) -> Result<()> {
        msg["jsonrpc"] = json!("2.0");
        let body = msg.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
        self.stdin.flush()?;
        Ok(())
    }
    fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.sequence += 1;
        self.send(json!({"method":method,"params":params,"id":self.sequence}))?;
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let msg = self
                .messages
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .context("LuaLS stopped or timed out")?;
            if msg.get("method").is_some() {
                self.send(json!({"id":msg["id"],"result":null}))?;
            } else if msg["id"] == self.sequence {
                if let Some(error) = msg.get("error") {
                    bail!("{}", error["message"]);
                }
                return Ok(msg["result"].clone());
            }
        }
    }
    fn query(
        &mut self,
        path: PathBuf,
        text: String,
        position: Value,
        rename: Option<String>,
    ) -> Result<Value> {
        if !path.starts_with(&self.root) || path.extension().and_then(|s| s.to_str()) != Some("lua")
        {
            bail!("Open a Lua file inside the workspace.");
        }
        let uri = uri(&path)?;
        if self.opened.insert(uri.clone()) {
            self.send(json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"lua","version":self.sequence,"text":text}}}))?;
        } else {
            self.send(json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":self.sequence},"contentChanges":[{"text":text}]}}))?;
        }
        let mut params = json!({"textDocument":{"uri":uri},"position":position});
        let (method, field) = if let Some(name) = rename {
            params["newName"] = name.into();
            ("textDocument/rename", "changes")
        } else {
            params["context"] = json!({"includeDeclaration":true});
            ("textDocument/references", "references")
        };
        let data = self.request(method, params)?;
        let mut output = Vec::new();
        let mut add = |key: &str, edit: &Value| -> Result<()> {
            let path = Url::parse(key)?
                .to_file_path()
                .map_err(|_| anyhow!("Invalid workspace file"))?
                .canonicalize()?;
            if !path.starts_with(&self.root)
                || path
                    .components()
                    .any(|c| c.as_os_str().eq_ignore_ascii_case(".git"))
            {
                bail!("LuaLS returned a file outside this project.");
            }
            output.push(json!({"path":path.to_string_lossy().trim_start_matches(r"\\?\"),"range":edit["range"],"text":edit["newText"]}));
            Ok(())
        };
        if field == "changes" {
            if let Some(groups) = data["changes"].as_object() {
                for (key, changes) in groups {
                    for change in changes.as_array().context("Invalid edits")? {
                        add(key, change)?;
                    }
                }
            } else if !data.is_null() {
                bail!("Expected text-only workspace edits.");
            }
        } else if let Some(locations) = data.as_array() {
            for loc in locations {
                add(loc["uri"].as_str().context("Missing location")?, loc)?;
            }
        }
        Ok(Value::Array(output))
    }
}

impl Language {
    pub fn close(&self) {
        *self.0.lock().unwrap() = None;
    }
}
#[tauri::command(async)]
pub fn lua_symbols(
    state: State<'_, Language>,
    root: String,
    path: String,
    text: String,
    position: Value,
    rename: Option<String>,
) -> Result<Value, String> {
    let mut slot = state.0.lock().unwrap();
    let result = (|| -> Result<Value> {
        let root = Path::new(&root).canonicalize()?;
        if slot.as_ref().map(|s| &s.root) != Some(&root) {
            *slot = Some(Server::open(root)?);
        }
        slot.as_mut()
            .unwrap()
            .query(Path::new(&path).canonicalize()?, text, position, rename)
    })();
    if result.is_err() {
        *slot = None;
    }
    result.map_err(|e| format!("{e:#}"))
}
#[test]
#[ignore = "requires an installed Lua Language Server"]
fn local_luals_references_and_rename() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.lua");
    let text = "local count = 1\nprint(count)\n";
    std::fs::write(&file, text).unwrap();
    let mut server = Server::open(dir.path().canonicalize().unwrap()).unwrap();
    for rename in [None, Some("price".to_owned())] {
        let results = server
            .query(
                file.canonicalize().unwrap(),
                text.into(),
                json!({"line":0,"character":7}),
                rename.clone(),
            )
            .unwrap();
        let refs = results.as_array().unwrap();
        assert_eq!(refs.len(), 2, "{refs:?}");
        if rename.is_some() {
            assert!(refs.iter().all(|e| e["text"] == "price"));
        }
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn framed_json_uses_byte_lengths() {
    let body = json!({"result":"héllo"}).to_string();
    let frame = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
    assert_eq!(
        read_message(&mut frame.as_bytes()).unwrap()["result"],
        "héllo"
    );
}
