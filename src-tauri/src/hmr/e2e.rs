//! Opt-in checks against a local installation. Never change a developer's server.
use super::*;
use std::time::{Duration, Instant};

const MANIFEST: &str = r#"fx_version 'cerulean'
game 'rdr3'
rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'
server_script 'server.lua'
client_script 'client.lua'
"#;

pub(crate) struct Fixture {
    pub hmr: Arc<HmrManager>,
    pub resource: PathBuf,
    pub dir: tempfile::TempDir,
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    for f in walkdir::WalkDir::new(from).follow_links(false) {
        let f = f?;
        let dest = to.join(f.path().strip_prefix(from)?);
        if f.file_type().is_dir() {
            fs::create_dir_all(dest)?;
        } else if f.file_type().is_file() {
            fs::copy(f.path(), dest)?;
        }
    }
    Ok(())
}

pub(crate) fn until<T>(label: &str, seconds: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(
            start.elapsed().as_secs() < seconds,
            "Timed out waiting for {label}"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

impl Fixture {
    pub(crate) fn start(server: &str, client: &str) -> Result<Self> {
        let local = PathBuf::from(
            std::env::var_os("SCOUT_E2E_SERVER")
                .context("Set SCOUT_E2E_SERVER to a local test server with server-data and cfx")?,
        );
        let root = local.join("server-data");
        std::net::TcpListener::bind(("127.0.0.1", 31179))
            .context("Test FXServer port 31179 is already in use.")?;
        let bin = local.join("cfx/FXServer.exe");
        anyhow::ensure!(bin.is_file(), "Missing server binary");
        let dir = tempfile::Builder::new().prefix("scout-live-").tempdir()?;
        let dest = dir.path();
        let resource = dest.join("resources/scout-live-test");
        fs::create_dir_all(&resource)?;
        fs::write(resource.join("fxmanifest.lua"), MANIFEST)?;
        fs::write(resource.join("server.lua"), server)?;
        fs::write(resource.join("client.lua"), client)?;
        let mut cfg=String::from("endpoint_add_tcp \"127.0.0.1:31179\"\nendpoint_add_udp \"127.0.0.1:31179\"\nsv_master1 \"\"\nsv_endpointprivacy true\nsv_maxclients 2\nsv_hostname \"Scout local debugger test\"\nsets sv_projectName \"Scout test\"\nsets sv_projectDesc \"Local debugger test\"\nset gamename rdr3\nsv_enforceGameBuild 1491\nset onesync on\nset scout_live_debug 1\n");
        // Use just the installed license for this temporary loopback instance. Do not print it or pass it on the command line.
        let config = fs::read_to_string(root.join("server.cfg"))?;
        let key = config
            .lines()
            .find_map(|line| {
                let mut words = line.split_whitespace();
                (words.next()? == "sv_licenseKey")
                    .then(|| words.next())
                    .flatten()
            })
            .context("Expected sv_licenseKey in the local test config")?
            .trim_matches('"');
        anyhow::ensure!(
            key.len() >= 12
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')),
            "Expected a local Cfx license"
        );
        cfg.push_str(&format!("sv_licenseKey \"{key}\"\n"));
        for path in [
            "[managers]/mapmanager",
            "[managers]/spawnmanager",
            "[gamemodes]/[maps]/redm-map-one",
            "[gamemodes]/basic-gamemode",
        ] {
            let src = root.join("resources").join(path);
            let name = src.file_name().unwrap();
            copy_dir(&src, &dest.join("resources").join(name))?;
            cfg.push_str(&format!("ensure {}\n", name.to_string_lossy()));
        }
        until("a free Scout bridge port", 5, || {
            std::net::TcpListener::bind(("127.0.0.1", HMR_BRIDGE_PORT))
                .ok()
                .map(drop)
        });
        let manager = Arc::new(HmrManager::with_token(
            generate_token(),
            dest.join("recovery.bin"),
        ));
        anyhow::ensure!(
            manager.status().bridge_running,
            "The test bridge could not start."
        );
        let cfg_path = dest.join("server.cfg");
        fs::write(&cfg_path, cfg)?;
        manager.install_companion(dest)?;
        fs::OpenOptions::new()
            .append(true)
            .open(&cfg_path)?
            .write_all(b"\nensure scout-live-test\n")?;
        manager.start_fxserver(dest, bin.to_str())?;
        let start = Instant::now();
        while !manager.status().companion_connected {
            if start.elapsed().as_secs() > 60 || !manager.status().fxserver_running {
                for line in manager.recent_logs().iter().filter(|l| {
                    l.level == "error"
                        || l.message.contains("failed")
                        || l.message.contains("Could not")
                }) {
                    let msg = line
                        .message
                        .replace(key, "[redacted]")
                        .replace(manager.bridge_token(), "[redacted]");
                    eprintln!("Server startup: {msg}");
                }
                anyhow::bail!("Isolated FXServer failed to connect to Scout");
            }
            thread::sleep(Duration::from_millis(200));
        }
        // The running server has consumed the startup config. Only the port is needed for launch.
        fs::write(&cfg_path, "endpoint_add_tcp \"127.0.0.1:31179\"\n")?;
        println!("Fresh loopback FXServer connected to Scout.");
        Ok(Self {
            hmr: manager,
            resource,
            dir,
        })
    }

    pub(crate) fn marker(&self, s: &str) -> Option<String> {
        self.hmr
            .recent_logs()
            .into_iter()
            .find(|l| l.source == "fxserver" && l.message.contains(s))
            .map(|l| l.message)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.hmr.stop_fxserver();
    }
}

const PROGRAM: &str = r#"local function subtotal(price)
    local tax = 2
    local result = price + tax
    return result
end
CreateThread(function()
    Wait(750)
    local item, api_key, metadata = 'bread', 'sample-value', {count=3, privateKey='sample-key'}
    local quantity = 3
    local sum = subtotal(quantity * 4)
    print('[scout-fixture] cost='..sum..' item='..item)
end)
"#;

impl Fixture {
    fn wait_status(&self, phase: &str, seconds: u64) -> live::Status {
        let start = Instant::now();
        loop {
            let status = self.hmr.live.status();
            if status.phase == phase {
                return status;
            }
            if start.elapsed().as_secs() >= seconds || status.phase == "idle" {
                for l in self.hmr.recent_logs().into_iter().filter(|l| {
                    l.message.contains("scout-hmr")
                        || l.message.contains("scout-live")
                        || l.message.contains("SCRIPT ERROR")
                }) {
                    if !l.message.contains("token") && !l.message.contains(self.hmr.bridge_token())
                    {
                        eprintln!("{}", l.message);
                    }
                }
                panic!("Expected {phase}. Actual {status:?}");
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn exercise(&self, side: live::Side) -> Result<()> {
        use live::Side::*;
        let file = self.resource.join(if side == Server {
            "server.lua"
        } else {
            "client.lua"
        });
        let program = fs::read_to_string(&file)?;
        let live = &self.hmr.live;
        until("debug companion", 10, || {
            live.status().connected.then_some(())
        });
        let status = live.begin(live::Target {
            root: self.dir.path().display().to_string(),
            path: file.display().to_string(),
            content: program.clone(),
            side,
            breaks: vec![10],
        })?;
        let id = status.id.unwrap();
        let first = self.wait_status("paused", 25).pause.unwrap();
        println!(
            "{side:?} paused at {}. Locals {:?}. Stack depth {}",
            first.line,
            first.locals,
            first.stack.len()
        );
        assert_eq!(first.line, 10);
        assert!(first
            .locals
            .iter()
            .any(|v| v.name == "api_key" && v.value == "<hidden>"));
        let table = &first
            .locals
            .iter()
            .find(|v| v.name == "metadata")
            .unwrap()
            .value;
        assert!(
            table.contains("count") && table.contains("<hidden>") && !table.contains("sample-key")
        );
        assert!(first
            .locals
            .iter()
            .any(|v| v.name == "quantity" && v.value == "3"));
        assert_eq!(fs::read_to_string(&file)?, program);
        assert!(!first.stack.is_empty());
        assert!(live
            .control(&id, "continue", Some(first.hit + 1), None)
            .is_err());
        let mut hit = first.hit;
        for (action, line) in [("into", 2), ("over", 3), ("out", 11)] {
            live.control(&id, action, Some(hit), None)?;
            let next = self.wait_status("paused", 12).pause.unwrap();
            println!("{side:?} step {action} -> {}. {:?}", next.line, next.locals);
            assert_eq!(next.line, line);
            assert!(next.hit > hit);
            if line == 11 {
                assert!(next
                    .locals
                    .iter()
                    .any(|v| v.name == "sum" && v.value == "14"));
            }
            hit = next.hit;
        }
        let cursor = self.hmr.last_log_seq();
        let game = game_log::redm_logs_dir();
        let after = game.as_ref().map(|d| game_log::read(d, None, 2).cursor);
        live.control(&id, "continue", Some(hit), None)?;
        self.wait_status("running", 10);
        let evidence = "[scout-fixture] cost=14 item=bread";
        until("actual post-resume print", 15, || {
            let observed = match side {
                Server => self
                    .hmr
                    .logs_after(cursor)
                    .iter()
                    .any(|l| l.source == "fxserver" && l.message.contains(evidence)),
                Client => game_log::read(game.as_ref()?, after.as_deref(), 200)
                    .lines
                    .iter()
                    .any(|l| l.contains(evidence)),
            };
            observed.then_some(())
        });
        println!("{side:?} observed {evidence} after resume");
        live.control(&id, "stop", None, None)?;
        let end = self.wait_status("idle", 12);
        assert_eq!(end.message, "Detached.");
        assert_eq!(fs::read_to_string(&file)?, program);
        Ok(())
    }
}

#[test]
#[ignore = "requires a local FXServer"]
fn live_server_breakpoints() -> Result<()> {
    let f = Fixture::start(PROGRAM, "")?;
    f.exercise(live::Side::Server)
}

#[test]
#[ignore = "requires a configured local FXServer"]
fn local_fxserver_runtime() -> Result<()> {
    let server = r#"CreateThread(function()
    local item = 42
    print(('[scout-fixture] server=%s local=%s info=%s yieldable=%s'):format(tostring(IsDuplicityVersion()),type(debug.getlocal),type(debug.getinfo),tostring(coroutine.isyieldable())))
    Wait(20)
    print('[scout-fixture] after wait '..item)
end)"#;
    let f = Fixture::start(server, "")?;
    assert!(f.resource.is_dir() && f.dir.path().exists());
    let caps = until("Cfx Lua capability", 8, || {
        f.marker("[scout-fixture] server=")
    });
    println!("{caps}");
    assert!(caps.contains("server=1 ") || caps.contains("server=true "));
    assert!(caps.contains("info=function yieldable=true"));
    assert!(until("resumed coroutine", 8, || f
        .marker("[scout-fixture] after wait"))
    .contains("42"));
    Ok(())
}
