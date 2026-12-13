use super::*;

const SOURCE: &str = "local cost = 14\nprint(cost)\n";

struct Test {
    root: tempfile::TempDir,
    dir: PathBuf,
    file: PathBuf,
    hub: Arc<LiveDebug>,
}

impl Test {
    fn new() -> Result<Self> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("resources/shop");
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("fxmanifest.lua"),
            "game 'rdr3'\nclient_script 'bill.lua'",
        )?;
        let file = dir.join("bill.lua");
        fs::write(&file, SOURCE)?;
        let hub = Arc::new(LiveDebug::new(root.path().join("journal.bin")));
        hub.state.lock().unwrap().owns_bridge = true;
        Ok(Self {
            root,
            dir,
            file,
            hub,
        })
    }

    fn target(&self, side: Side) -> Target {
        Target {
            root: self.root.path().display().to_string(),
            path: self.file.display().to_string(),
            content: SOURCE.into(),
            side,
            breaks: vec![2],
        }
    }
    fn exchange(&self, req: Value) -> Value {
        let (code, response) = self.hub.poll(&req.to_string());
        assert_eq!(code, 200);
        serde_json::from_str(&response).unwrap()
    }

    #[cfg(windows)]
    fn load(&self) -> Result<String> {
        self.exchange(json!({"safe":true, "player":17}));
        let id = self.hub.begin(self.target(Side::Client))?.id.unwrap();
        assert_eq!(
            self.exchange(json!({"safe":true, "player":17}))["phase"],
            "inspecting"
        );
        let wire = self.exchange(json!({"safe":true,"player":17,"directory":self.dir,"id":id}));
        assert_eq!(wire["phase"], "loading");
        assert!(wire.get("source").is_none() && wire.get("path").is_none());
        Ok(id)
    }
}

#[test]
fn saves_and_undo_respect_the_attachment_until_detached() -> Result<()> {
    let t = Test::new()?;
    let store = crate::harness::checkpoints::CheckpointStore::new().with_debugger(t.hub.clone());
    fs::write(&t.file, "old")?;
    let id = store
        .save(&t.file, Some("old".into()), SOURCE, "editor")?
        .id;
    t.exchange(json!({"safe":true}));
    t.hub.begin(t.target(Side::Server))?;
    let err = store
        .save(&t.file, Some(SOURCE.into()), "changed", "edit_file")
        .unwrap_err();
    assert!(err.to_string().contains("Detach"));
    assert!(store
        .revert(&id)
        .unwrap_err()
        .to_string()
        .contains("Detach"));
    assert_eq!(fs::read_to_string(&t.file)?, SOURCE);
    t.hub.shutdown();
    store.revert(&id)?;
    assert_eq!(fs::read_to_string(&t.file)?, "old");
    Ok(())
}

#[test]
fn requires_a_private_companion_and_the_matching_running_resource() -> Result<()> {
    let t = Test::new()?;
    assert!(t.hub.begin(t.target(Side::Server)).is_err());
    t.exchange(json!({"safe":false}));
    assert!(t.hub.begin(t.target(Side::Server)).is_err());
    t.exchange(json!({"safe":true}));
    assert!(t.hub.begin(t.target(Side::Client)).is_err());
    let mut stale = t.target(Side::Server);
    stale.content.push_str("-- changed");
    assert!(t.hub.begin(stale).is_err());
    let id = t.hub.begin(t.target(Side::Server))?.id.unwrap();
    assert!(t.hub.begin(t.target(Side::Server)).is_err());
    assert!(t.hub.guard_edits([t.dir.as_path()]).is_err());
    assert!(t.hub.guard_edits([t.file.as_path()]).is_err());
    assert!(t
        .hub
        .guard_edits([t.dir.join("fxmanifest.lua").as_path()])
        .is_ok());
    assert!(t.hub.control("old-session", "stop", None, None).is_err());
    let wrong = t.exchange(json!({"safe":true,"id":id,"directory":t.root.path()}));
    assert_eq!(wrong["phase"], "stopping");
    assert!(!wrong["reload"].as_bool().unwrap());
    assert!(t.hub.status().message.contains("not the open resource"));
    assert_eq!(fs::read_to_string(&t.file)?, SOURCE);
    assert!(!t.hub.journal.exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_changed_player_restores_the_source_even_during_load() -> Result<()> {
    use crate::harness::checkpoints::CheckpointStore;
    let t = Test::new()?;
    let id = t.load()?;
    let compiled = fs::read_to_string(&t.file)?;
    assert!(has_probe(compiled.as_bytes()));
    assert_eq!(t.hub.during_reload(&t.file, compiled.clone()), SOURCE);
    assert!(CheckpointStore::new()
        .save(&t.file, Some(compiled), "modified", "editor")
        .is_err());
    let wire = t.exchange(
        json!({"safe":true,"id":id,"directory":t.dir,"player":18,"events":[{"kind":"ready"}]}),
    );
    assert_eq!(wire["phase"], "stopping");
    assert!(t.hub.status().message.contains("players changed"));
    assert_eq!(fs::read_to_string(&t.file)?, SOURCE);
    assert!(!t.hub.journal.exists());
    t.exchange(json!({"safe":true,"id":id,"events":[{"kind":"stopped"}]}));
    assert!(t.hub.status().id.is_none());
    assert!(t.hub.guard_edits([t.file.as_path()]).is_ok());
    Ok(())
}

#[cfg(windows)]
#[test]
fn pause_controls_are_scoped_to_a_hit_and_expire_when_the_ui_disappears() -> Result<()> {
    let t = Test::new()?;
    let id = t.load()?;
    let events = |list: Value| {
        t.exchange(json!({"safe":true,"player":17,"id":id,"directory":t.dir,"events":list}))
    };
    let pause = json!({"kind":"paused","line":2,"hit":1,"locals":[{"name":"cost","value":"14","kind":"number"}]});
    let wire = events(json!([{"kind":"ready"},pause]));
    assert_eq!(wire["phase"], "paused");
    assert_eq!(fs::read_to_string(&t.file)?, SOURCE);
    assert_eq!(t.hub.status().pause.unwrap().locals[0].value, "14");
    assert!(t.hub.control(&id, "breaks", None, Some(vec![3])).is_err());
    assert!(t
        .hub
        .control(&id, "breaks", None, Some(vec![]))?
        .breaks
        .is_empty());
    assert!(t.hub.control(&id, "continue", Some(2), None).is_err());
    t.hub.control(&id, "continue", Some(1), None)?;
    let resume = events(json!([pause,{"kind":"resumed","seq":0,"hit":1}]));
    assert_eq!(resume["phase"], "resuming");
    assert_eq!(
        events(json!([{"kind":"resumed","seq":resume["seq"],"hit":1},pause]))["phase"],
        "running"
    );
    assert!(t.hub.status().pause.is_none());
    t.hub.control(&id, "pause", None, None)?;
    assert_eq!(
        events(json!([{"kind":"paused","hit":2,"line":1}]))["phase"],
        "paused"
    );
    t.hub.state.lock().unwrap().active.as_mut().unwrap().ui =
        Instant::now() - Duration::from_secs(16);
    let stopped = events(json!([]));
    assert_eq!(stopped["action"], "stop");
    assert!(t.hub.status().message.contains("IDE stopped responding"));
    assert_eq!(fs::read_to_string(&t.file)?, SOURCE);
    Ok(())
}

#[cfg(windows)]
#[test]
fn lost_companion_during_reload_restores_the_disk_and_stops_the_session() -> Result<()> {
    let t = Test::new()?;
    t.load()?;
    t.hub.state.lock().unwrap().peer = Some(Instant::now() - Duration::from_secs(6));
    assert_eq!(t.hub.status().phase, "stopping");
    assert_eq!(fs::read_to_string(&t.file)?, SOURCE);
    t.hub.state.lock().unwrap().active.as_mut().unwrap().changed =
        Instant::now() - Duration::from_secs(10);
    assert_eq!(t.hub.status().phase, "idle");
    assert!(t.hub.status().message.contains("No restart confirmation"));
    Ok(())
}
