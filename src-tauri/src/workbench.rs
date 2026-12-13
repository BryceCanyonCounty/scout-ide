use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::Mutex,
};
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub struct Workbench {
    watcher: Mutex<Option<RecommendedWatcher>>,
    terminal: Mutex<Option<Terminal>>,
}

#[tauri::command(async)]
pub fn watch_workspace(
    app: AppHandle,
    state: State<'_, Workbench>,
    language: State<'_, crate::language::Language>,
    root: Option<String>,
) -> Result<(), String> {
    language.close();
    let mut current = state.watcher.lock().unwrap();
    *current = None;
    let Some(root) = root else { return Ok(()) };
    let folder = PathBuf::from(&root);
    *current = Some(watch_folder(folder, move |paths| {
        let _ = app.emit("workspace-changed", (&root, paths));
    })?);
    Ok(())
}

fn watch_folder(
    folder: PathBuf,
    publish: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> Result<RecommendedWatcher, String> {
    let base = folder.clone();
    let mut watcher = notify::recommended_watcher(move |evt: notify::Result<notify::Event>| {
        let Ok(evt) = evt else { return };
        if evt.kind.is_access() {
            return;
        }
        let paths: Vec<_> = evt
            .paths
            .into_iter()
            .filter(|p| {
                !p.strip_prefix(&base).unwrap_or(p).components().any(|c| {
                    matches!(
                        c.as_os_str().to_str(),
                        Some(
                            ".git"
                                | ".scout"
                                | "node_modules"
                                | "dist"
                                | "cache"
                                | "raw_corpus"
                                | "target"
                        )
                    )
                })
            })
            .collect();
        if !paths.is_empty() {
            publish(paths);
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(&folder, RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;
    Ok(watcher)
}

struct Terminal {
    id: String,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 300),
        cols: cols.clamp(10, 500),
        ..Default::default()
    }
}

#[tauri::command(async)]
pub fn open_terminal(
    app: AppHandle,
    state: State<'_, Workbench>,
    root: String,
    id: String,
    rows: u16,
    cols: u16,
) -> Result<(), String> {
    let mut guard = state.terminal.lock().unwrap();
    let session = id.clone();
    *guard = Some(start_shell(&root, id, rows, cols, move |data| {
        app.emit("terminal-data", (&session, data)).is_ok()
    })?);
    Ok(())
}

fn start_shell(
    root: &str,
    id: String,
    rows: u16,
    cols: u16,
    emit: impl Fn(&[u8]) -> bool + Send + 'static,
) -> Result<Terminal, String> {
    let pair = native_pty_system()
        .openpty(size(rows, cols))
        .map_err(|e| e.to_string())?;
    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    let mut cmd = CommandBuilder::new(if cfg!(windows) {
        r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
    } else {
        "/bin/sh"
    });
    if cfg!(windows) {
        cmd.arg("-NoLogo");
        cmd.arg("-NoProfile");
    }
    let cwd = PathBuf::from(root);
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err("Choose an existing workspace folder.".into());
    }
    cmd.cwd(cwd);
    let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    let terminal = Terminal {
        id,
        master: pair.master,
        child,
        writer,
    };
    std::thread::spawn(move || {
        let mut buf = [0; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            if !emit(&buf[..n]) {
                break;
            }
        }
        emit(&[]);
    });
    Ok(terminal)
}

#[test]
fn native_watcher_observes_a_nested_edit() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("resources");
    std::fs::create_dir(&nested).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let _watch = watch_folder(dir.path().to_owned(), move |p| {
        let _ = tx.send(p);
    })
    .unwrap();
    std::fs::write(nested.join("example.lua"), "print(1)").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let files = rx
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .unwrap();
        if files.iter().any(|p| p.ends_with("example.lua")) {
            break;
        }
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires an interactive Windows pseudoconsole"]
fn real_shell_reads_workspace_and_resizes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("fixture.txt"), "scout-pty-ready").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut term = start_shell(
        dir.path().to_str().unwrap(),
        "test".into(),
        24,
        80,
        move |data| tx.send(data.to_vec()).is_ok(),
    )
    .unwrap();
    term.master.resize(size(28, 100)).unwrap();
    // ConPTY inherits the cursor. Answer its device status report just like xterm.
    let mut sent = false;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    let mut output = Vec::new();
    loop {
        let bytes = rx
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .unwrap_or_else(|e| panic!("{e} {:?}", String::from_utf8_lossy(&output)));
        assert!(!bytes.is_empty());
        output.extend(bytes);
        if !sent && String::from_utf8_lossy(&output).contains("\x1b[6n") {
            term.writer
                .write_all(b"\x1b[1;1RGet-Content -LiteralPath .\\fixture.txt\r")
                .unwrap();
            term.writer.flush().unwrap();
            sent = true;
        }
        if String::from_utf8_lossy(&output).contains("scout-pty-ready") {
            break;
        }
    }
}

#[tauri::command(async)]
pub fn terminal_input(
    state: State<'_, Workbench>,
    id: String,
    data: Option<String>,
    cols: Option<u16>,
    rows: Option<u16>,
) -> Result<(), String> {
    let mut guard = state.terminal.lock().unwrap();
    let Some(t) = guard.as_mut().filter(|t| t.id == id) else {
        return Ok(());
    };
    if let Some(text) = data {
        t.writer
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string())?;
        t.writer.flush().map_err(|e| e.to_string())?;
    } else if let (Some(cols), Some(rows)) = (cols, rows) {
        t.master
            .resize(size(rows, cols))
            .map_err(|e| e.to_string())?;
    } else {
        *guard = None;
    }
    Ok(())
}
