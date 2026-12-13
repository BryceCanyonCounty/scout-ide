use super::*;
use serde_json::json;

#[test]
fn studio_contracts_require_consent_and_known_versions() {
    let m:Value=serde_json::from_str(include_str!("../../../packages/plugins/market-kit/plugin.json")).unwrap();
    let raw=json!({"manifest":m,"main":include_str!("../../../packages/plugins/market-kit/main.lua")}).to_string();
    let package=Package::parse(&raw).unwrap();
    assert!(package.manifest.studio.is_some());
    for (path,value) in [
        ("/permissions",json!(["panel"])),
        ("/studio/api",json!(2)),
        ("/studio/actions/0/event",json!("unscoped")),
        ("/studio/fields/0/field",json!("source")),
        ("/studio/fields/0/choices/0/value",json!("bad name")),
        ("/studio/adapters/0/resource",json!("../folder")),
        ("/studio/adapters/0/contract",json!(2)),
        ("/studio/cases/0/tests",json!(["unknown"])),
        ("/studio/cases/0/id",json!("bell")),
    ] {
        let mut invalid=m.clone();
        *invalid.pointer_mut(path).unwrap()=value;
        let changed=json!({"manifest":invalid,"main":"return {}"}).to_string();
        assert!(Package::parse(&changed).is_err(),"{path}");
    }
}

fn spec(main: &str) -> String {
    json!({"manifest":{"api":1,"id":"demo.tools","version":"1.0.0","name":"Test","description":"Test plugin","permissions":["editor.read","workspace.read","changes.propose","storage","panel","diagnostics","debug.observe"],"events":["open","save","debug_pause"],"commands":[{"id":"fix","title":"Fix"}]},"main":main}).to_string()
}
#[test]
fn valid_contracts_only() {
    assert!(Package::parse(&spec("return {}")).is_ok());
    for invalid in [
        spec("local +"),
        spec("return {}").replace("workspace.read", "shell"),
        spec("return {}").replace("demo.tools", "../demo"),
        spec("return {}").replace("1.0.0", "bad"),
        spec("return {}").replace("\"api\":1", "\"api\":2"),
        spec("return {}").replace("editor.read", "storage"),
    ] {
        assert!(Package::parse(&invalid).is_err());
    }
}

#[test]
fn scope_is_bounded() {
    for p in [
        "../main.lua",
        "resource/.git/test.lua",
        "C:/script.lua",
        "file.lua:other",
        "bad//path.lua",
        "server.cfg",
        "test/.env",
        "node_modules/example.lua",
        "inner/../other.lua",
        "cfg/data.json",
        "hello.exe",
        "x\\server.lua",
    ] {
        assert!(!context::eligible(p), "{p}");
    }
    assert!(context::eligible("resources/[local]/test/main.lua"));
}

fn example(version: &str) -> (Package, String) {
    let mut manifest: Value = serde_json::from_str(include_str!(
        "../../../packages/plugins/resource-notes/plugin.json"
    ))
    .unwrap();
    manifest["version"] = json!(version);
    let raw=json!({"manifest":manifest,"main":include_str!("../../../packages/plugins/resource-notes/main.lua")}).to_string();
    (Package::parse(&raw).unwrap(), raw)
}

fn change(p: &Package, root: &str, action: &str) -> Change {
    Change {
        root: root.into(),
        id: p.manifest.id.clone(),
        action: action.into(),
        fingerprint: p.fingerprint(),
        settings: None,
    }
}
fn invocation(p: &Package, root: &str, event: &str) -> Invocation {
    Invocation {
        root: root.into(),
        id: p.manifest.id.clone(),
        fingerprint: p.fingerprint(),
        event: event.into(),
        command: None,
        input: None,
        editor: None,
        debug: None,
    }
}

#[cfg(windows)]
#[test]
fn version_consent_is_scoped_revocable_and_survives_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let elsewhere = tempfile::tempdir()?;
    let root = dir.path().to_str().unwrap();
    let host = Plugins::new(dir.path().join("app"));
    let (p, raw) = example("1.0.0");
    let hash = p.fingerprint();
    assert!(host.install(&raw, "different", None).is_err());
    host.install(&raw, &hash, None)?;
    assert!(!host.list(Some(root))?[0].enabled);
    assert!(host.invoke(invocation(&p, root, "activate")).is_err());
    host.change(change(&p, root, "enable"))?;
    let host = Plugins::new(dir.path().join("app"));
    assert!(host.list(Some(root))?[0].enabled);
    assert!(!host.list(Some(elsewhere.path().to_str().unwrap()))?[0].enabled);
    assert!(host
        .invoke(invocation(&p, elsewhere.path().to_str().unwrap(), "open"))
        .is_err());
    let mut settings = change(&p, root, "settings");
    settings.settings = Some(BTreeMap::from([("warnings".into(), json!("bad"))]));
    assert!(host.change(settings).is_err());
    let (v2, updated) = example("1.1.0");
    assert!(host.install(&updated, &v2.fingerprint(), None).is_err());
    host.install(&updated, &v2.fingerprint(), Some(hash))?;
    assert!(!host.list(Some(root))?[0].enabled);
    assert!(host.change(change(&p, root, "enable")).is_err());
    host.change(change(&v2, root, "rollback"))?;
    assert!(!host.list(Some(root))?[0].enabled);
    host.change(change(&p, root, "uninstall"))?;
    assert!(host.list(Some(root))?.is_empty());
    Ok(())
}

#[test]
fn command_snapshot_does_not_include_secrets_or_external_paths() -> Result<()> {
    let project = tempfile::tempdir()?;
    let root = project.path().to_str().unwrap();
    fs::write(project.path().join("server.cfg"), "dummy")?;
    fs::write(project.path().join("main.lua"), "local value=1\r\n")?;
    fs::create_dir(project.path().join(".scout"))?;
    fs::write(project.path().join(".scout/private.lua"), "private")?;
    let (p, _) = example("1.0.0");
    let mut req = invocation(&p, root, "command");
    req.command = Some("todos".into());
    let snap = Snapshot::build(&p.manifest, &req, BTreeMap::new())?;
    assert_eq!(snap.files.len(), 1);
    fs::write(project.path().join("new.lua"), "created since snapshot")?;
    for name in [
        "../other.lua",
        "C:/external.lua",
        "server.cfg",
        ".git/hook.lua",
        "new.lua",
    ] {
        assert!(snap
            .proposals(
                &p.manifest,
                root,
                BTreeMap::from([(name.into(), "forbidden".into())])
            )
            .is_err());
    }
    let changes = snap.proposals(
        &p.manifest,
        root,
        BTreeMap::from([("main.lua".into(), "local value=2\n".into())]),
    )?;
    assert_eq!(changes[0].expected.as_deref(), Some("local value=1\r\n"));
    assert_eq!(changes[0].content, "local value=2\r\n");
    Ok(())
}

#[test]
fn event_payloads_only_expose_the_authorized_snapshot() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_str().unwrap();
    let path = dir.path().join("client.lua");
    fs::write(&path, "-- saved")?;
    let (mut p, _) = example("1.0.0");
    let mut req = invocation(&p, root, "debug_pause");
    req.command = Some("header".into());
    req.input = Some("user text".into());
    req.debug = Some(context::DebugEvent {
        side: crate::hmr::live::Side::Client,
        resource: "shop".into(),
        line: 3,
    });
    req.editor = Some(context::Editor {
        path: path.display().to_string(),
        content: "-- unsaved".into(),
        selection: "previous tab".into(),
        line: 1,
        column: 1,
    });
    let snapshot = || Snapshot::build(&p.manifest, &req, BTreeMap::new());
    let stop = snapshot()?;
    assert_eq!(stop.ctx.debug.unwrap().line, 3);
    assert!(stop.ctx.command.is_none() && stop.ctx.input.is_none());
    assert!(stop.ctx.editor.is_none() && stop.files.is_empty());
    req.event = "open".into();
    let open = Snapshot::build(&p.manifest, &req, BTreeMap::new())?;
    assert!(open.ctx.debug.is_none() && open.ctx.input.is_none());
    let editor = open.ctx.editor.as_ref().unwrap();
    assert_eq!(editor.path, "client.lua");
    assert_eq!(editor.content, "-- unsaved");
    assert_eq!(editor.selection, "");
    assert_eq!(open.files["client.lua"], "-- saved");
    assert!(open
        .proposals(
            &p.manifest,
            root,
            BTreeMap::from([("client.lua".into(), "change".into())])
        )
        .is_err());
    p.manifest
        .permissions
        .retain(|v| v != "editor.read" && v != "diagnostics");
    let limited = Snapshot::build(&p.manifest, &req, BTreeMap::new())?;
    assert!(limited.ctx.editor.is_none() && limited.files.is_empty());
    req.event = "unknown".into();
    assert!(Snapshot::build(&p.manifest, &req, BTreeMap::new()).is_err());
    Ok(())
}

#[cfg(windows)]
#[test]
fn consecutive_worker_errors_revoke_only_the_affected_workspace() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let root = dir.path().to_str().unwrap();
    let second = other.path().to_str().unwrap();
    let (p, raw) = example("1.0.0");
    let mut host = Plugins::new(dir.path().join("app"));
    host.run = |_, req| {
        ensure!(req.ctx.event != "save", "Callback failed");
        let mut result = runtime::Effects::default();
        result
            .notifications
            .push(req.storage.get("last").cloned().unwrap_or_default());
        result.storage.insert("last".into(), req.ctx.event);
        Ok(result)
    };
    host.install(&raw, &p.fingerprint(), None)?;
    for space in [root, second] {
        host.change(change(&p, space, "enable"))?;
    }
    let run = |folder, event| host.invoke(invocation(&p, folder, event));
    assert_eq!(run(root, "activate")?.notifications, [""]);
    assert!(run(root, "save").is_err());
    assert_eq!(host.list(Some(root))?[0].failures, 1);
    assert_eq!(run(root, "open")?.notifications, ["activate"]);
    assert_eq!(host.list(Some(root))?[0].failures, 0);
    assert_eq!(run(second, "open")?.notifications, [""]);
    for n in 1..=3 {
        assert!(run(root, "save").is_err());
        let status = &host.list(Some(root))?[0];
        assert_eq!(status.failures, n);
        assert_eq!(status.enabled, n < 3);
    }
    assert!(run(root, "open").is_err());
    assert_eq!(run(second, "open")?.notifications, ["open"]);
    host.change(change(&p, root, "clear"))?;
    host.change(change(&p, root, "enable"))?;
    assert_eq!(run(root, "activate")?.notifications, [""]);
    Ok(())
}

#[cfg(windows)]
#[test]
#[ignore = "needs a freshly built Scout executable"]
fn real_plugin_worker_lifecycle() -> Result<()> {
    use crate::harness::checkpoints::CheckpointStore;
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_str().unwrap();
    let file = dir.path().join("main.lua");
    let original = "-- TODO sample\nprint(1)\n";
    fs::write(&file, original)?;
    let mut host = Plugins::new(dir.path().join("app"));
    host.exe = PathBuf::from(
        std::env::var_os("SCOUT_PLUGIN_EXE").context("Set SCOUT_PLUGIN_EXE to the built app.")?,
    );
    let (p, raw) = example("1.0.0");
    host.install(&raw, &p.fingerprint(), None)?;
    host.change(change(&p, root, "enable"))?;
    assert!(host
        .invoke(invocation(&p, root, "activate"))?
        .panel
        .is_some());
    let mut req = invocation(&p, root, "open");
    req.editor = Some(context::Editor {
        path: file.display().to_string(),
        content: original.into(),
        line: 1,
        column: 1,
        selection: String::new(),
    });
    assert_eq!(host.invoke(req)?.diagnostics[0].line, 1);
    let mut req = invocation(&p, root, "command");
    req.command = Some("header".into());
    req.input = Some("test edit".into());
    req.editor = Some(context::Editor {
        path: file.display().to_string(),
        content: original.into(),
        line: 1,
        column: 1,
        selection: String::new(),
    });
    let response = host.invoke(req)?;
    assert_eq!(fs::read_to_string(&file)?, original);
    let store = CheckpointStore::new();
    let id = store.commit(response.edits, "plugin")?.remove(0).id;
    assert!(fs::read_to_string(&file)?.starts_with("-- test edit"));
    store.revert(&id)?;
    assert_eq!(fs::read_to_string(&file)?, original);
    let mut req = invocation(&p, root, "debug_pause");
    req.debug = Some(context::DebugEvent {
        side: crate::hmr::live::Side::Server,
        resource: "test".into(),
        line: 32,
    });
    host.invoke(req)?;
    let mut req = invocation(&p, root, "command");
    req.command = Some("last-stop".into());
    assert!(host.invoke(req)?.panel.unwrap().body.contains("line 32"));
    host.invoke(invocation(&p, root, "deactivate"))?;
    host.change(change(&p, root, "disable"))?;
    assert!(host.invoke(invocation(&p, root, "command")).is_err());
    let bad = spec("while true do end");
    let bad_pack = Package::parse(&bad)?;
    host.install(&bad, &bad_pack.fingerprint(), None)?;
    host.change(change(&bad_pack, root, "enable"))?;
    assert!(host
        .invoke(invocation(&bad_pack, root, "activate"))
        .is_err());
    assert!(host.list(Some(root))?.iter().all(|p| !p.enabled));
    Ok(())
}
