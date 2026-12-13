// Playwright can send the panel request to the native harness instead of stubbing
// a completion. Compiled only into Rust tests and restricted to disposable input.
#[test]
#[ignore = "requires an isolated local model and a headless Scout frontend"]
fn local_panel_fixture() {
    use std::{env, fs, io::Write, path::Path};
    let endpoint = env::var("SCOUT_PANEL_URL").unwrap();
    let base = tauri::Url::parse(&endpoint).unwrap();
    assert!(
        base.scheme() == "http" && base.host_str() == Some("127.0.0.1") && base.path() == "/v1"
    );
    let input: Value =
        serde_json::from_slice(&fs::read(env::var("SCOUT_PANEL_INPUT").unwrap()).unwrap()).unwrap();
    let mut req: AgentTurnRequest = serde_json::from_value(input["request"].clone()).unwrap();
    assert_eq!(req.provider, "slm");
    assert_eq!(req.origin.as_deref(), Some("review-panel"));
    assert_eq!(req.execution_mode.as_deref(), Some("build"));
    assert!(req.api_key.is_none());
    assert_eq!(req.tool_scope.as_deref(), Some("focused"));
    let panel = req.workspace_root.take().unwrap().replace('\\', "/");
    assert_eq!(panel, "C:/studio-trial/tax-office");
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let path = temp.path().to_string_lossy().into_owned();
    let files = input["files"].as_object().unwrap();
    assert_eq!(files.len(), 2);
    for (name, code) in files {
        assert!(matches!(name.as_str(), "fxmanifest.lua" | "client.lua"));
        fs::write(root.join(name), code.as_str().unwrap()).unwrap();
    }
    assert_eq!(
        req.active_file_path.as_ref().unwrap().replace('\\', "/"),
        format!("{panel}/client.lua")
    );
    assert_eq!(
        req.active_file_content.as_deref(),
        files["client.lua"].as_str()
    );
    assert_eq!(req.action_plan.as_ref().unwrap().client, vec!["client.lua"]);
    req.active_file_path = Some(
        temp.path()
            .join("client.lua")
            .to_string_lossy()
            .into_owned(),
    );
    req.workspace_root = Some(path.clone());
    req.base_url = Some(endpoint);
    req.api_key = Some(env::var("SCOUT_PANEL_KEY").unwrap());
    req.redlookup_mcp_url = None;
    req.server_root = None;
    req.seed = Some(115);
    req.enabled_skills = None;
    if let Some(attachments) = &mut req.attached_context {
        for item in attachments {
            item.content = item.content.replace(&panel, &path);
            for attached in item.paths.iter_mut().flatten() {
                *attached = attached.replace(&panel, &path);
            }
        }
    }
    let mut svc = services(true);
    svc.proposal = Some(Default::default());
    let result = run_agent_turn(req, &svc, &|_| {}).unwrap();
    let mut response = json!(result);
    let mut proposals = svc.proposal.take().unwrap().finish();
    for p in &mut proposals {
        let relative = Path::new(&p.path).canonicalize().unwrap();
        let file = relative.strip_prefix(&root).unwrap();
        p.path = format!("{panel}/{}", file.to_string_lossy().replace('\\', "/"));
    }
    // Neither the service nor any model tool may bypass proposal review.
    for (name, code) in files {
        assert_eq!(
            fs::read_to_string(root.join(name)).unwrap(),
            code.as_str().unwrap()
        );
    }
    assert_eq!(fs::read_dir(&root).unwrap().count(), files.len());
    response["edited_files"] = json!([]);
    response["proposed"] = json!(proposals);
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(env::var("SCOUT_PANEL_OUTPUT").unwrap())
        .unwrap();
    writeln!(out, "{}", response).unwrap();
}

// The local evaluation launcher passes prompts and disposable input files only.
// It retains assertions outside the process and grades the returned proposals afterwards.
#[test]
#[ignore = "requires an isolated local language model and a frozen fixture suite"]
fn local_contract_suite() {
    use std::{env, fs, io::BufRead, time::Instant};
    let url = env::var("SCOUT_EVAL_URL").expect("SCOUT_EVAL_URL");
    let base = tauri::Url::parse(&url).unwrap();
    assert!(base.scheme() == "http" && base.host_str() == Some("127.0.0.1"));
    let input = fs::File::open(env::var("SCOUT_EVAL_CASES").unwrap()).unwrap();
    let mut output = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(env::var("SCOUT_EVAL_RESULTS").unwrap())
        .unwrap();
    let mut svc = services(true);
    for line in std::io::BufReader::new(input).lines() {
        let row: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let prompt = row["prompt"].as_str().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_string_lossy().into_owned();
        let mut ask = request(prompt, row["mode"].as_str().unwrap());
        ask.seed = Some(row["seed"].as_u64().unwrap() as u32);
        ask.tool_scope = Some(row["scope"].as_str().unwrap().into());
        ask.origin = Some("contract-suite".into());
        ask.base_url = Some(url.clone());
        if let Some(files) = row["files"].as_object() {
            for (name, content) in files {
                let dest = resolve_in_workspace(Some(&root), name, Access::Write).unwrap();
                fs::create_dir_all(dest.parent().unwrap()).unwrap();
                fs::write(&dest, content.as_str().unwrap()).unwrap();
            }
            ask.workspace_root = Some(root.clone());
            if let Some(active) = row["active"].as_str() {
                ask.active_file_path = Some(
                    resolve_in_workspace(Some(&root), active, Access::Read)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
                ask.active_file_content = Some(files[active].as_str().unwrap().to_owned());
            }
            ask.action_plan = serde_json::from_value(row["action_plan"].clone()).unwrap();
            if let Some(description) = row["context"].as_str() {
                ask.attached_context=Some(serde_json::from_value(json!([{"kind":"diagnostics","label":"Current script","content":description,"paths":null}])).unwrap())
            }
        }
        svc.proposal = Some(Default::default());
        let started = Instant::now();
        let events = Mutex::new(vec![]);
        let res = run_agent_turn(ask, &svc, &|ev| {
            events.lock().unwrap().push(json!({"ms":started.elapsed().as_millis(),"kind":ev.kind,"tool":ev.tool,"ok":ev.ok}))
        });
        let proposals = svc
            .proposal
            .take()
            .unwrap()
            .finish()
            .into_iter()
            .map(|file| {
                let relative = std::path::Path::new(&file.path)
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                json!({"file":relative,"code":file.content})
            })
            .collect::<Vec<_>>();
        let row = json!({"name":row["name"],"seed":row["seed"],"mode":row["mode"],"scope":row["scope"],
            "model_notes":res.as_ref().ok().and_then(|r|r.model_notes.as_deref()),
            "usage":res.as_ref().ok().map(|r|&r.budget),"reply":res.as_ref().ok().map(|r|&r.reply),
            "error":res.as_ref().err().map(|s|s.to_string()),"traces":res.as_ref().ok().map(|r|&r.traces),
            "events":events.into_inner().unwrap(),"proposals":proposals,"elapsed_ms":started.elapsed().as_millis()});
        writeln!(
            &mut output,
            "{}",
            row.to_string()
                .replace(&root.replace('\\', "\\\\"), "<fixture>")
        )
        .unwrap();
        output.flush().unwrap();
        println!("{} {} · {}ms", row["scope"], row["name"], row["elapsed_ms"]);
    }
}
