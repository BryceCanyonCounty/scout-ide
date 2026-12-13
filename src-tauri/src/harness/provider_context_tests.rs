// Exercise all three wire formats against an ephemeral loopback test server.
fn remote_turn(
    provider: &str,
    scope: &str,
    replies: Vec<Value>,
) -> (Result<AgentTurnResponse>, Vec<Value>) {
    let services = services(false);
    let (base, seen) = fake_model(replies);
    let mut req = request("Explain the prompt", "plan");
    req.provider = provider.into();
    req.api_key = Some("unit-test".into());
    req.base_url = Some(base.clone());
    req.model = "unit-test".into();
    req.tool_scope = Some(scope.into());
    req.workspace_root = Some("PRIVATE_ROOT".into());
    req.server_root = Some("PRIVATE_SERVER".into());
    req.active_file_path = Some("PRIVATE_FILE.lua".into());
    req.active_file_content = Some("PRIVATE_BUFFER".into());
    req.selected_text = Some("PRIVATE_SELECTION".into());
    req.attached_context = Some(vec![serde_json::from_value(json!({
        "kind":"diagnostics","label":"PRIVATE_LABEL","content":"PRIVATE_PROJECT"
    }))
    .unwrap()]);
    let answer = if provider == "openai" {
        req.restrict_context();
        let (_, budget) = compact_chat_history(&[], provider, false);
        let sys = build_system_prompt(&req, &services, false);
        responses::run_openai_responses_loop(
            &base,
            &req,
            &sys,
            &[],
            budget,
            &services,
            &|_| {},
            false,
            4,
        )
    } else {
        run_agent_turn(req, &services, &|_| {})
    };
    let sent = seen.lock().unwrap().clone();
    (answer, sent)
}

fn wire(provider: &str) -> (Value, Value) {
    match provider {
        "anthropic" => (
            json!({"content":[{"type":"tool_use","id":"1","name":"discover_tools","input":{}}],"stop_reason":"tool_use"}),
            json!({"content":[{"type":"text","text":"Here is a short answer."}],"stop_reason":"end_turn"}),
        ),
        "openai" => (
            json!({"output":[{"type":"function_call","call_id":"1","name":"discover_tools","arguments":"{}"}]}),
            json!({"output":[{"type":"message","content":[{"type":"output_text","text":"Here is a short answer."}]}]}),
        ),
        _ => (
            json!({"choices":[{"message":{"role":"assistant","content":"","tool_calls":[{"id":"1","type":"function","function":{"name":"discover_tools","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}),
            json!({"choices":[{"message":{"role":"assistant","content":"Here is a short answer."},"finish_reason":"stop"}]}),
        ),
    }
}

#[test]
fn chat_drops_all_editor_inputs_and_refuses_unsolicited_tools() {
    for provider in ["anthropic", "openai", "custom"] {
        let (call, answer) = wire(provider);
        let (res, sent) = remote_turn(provider, "chat", vec![answer]);
        assert!(res.unwrap().traces.is_empty());
        assert_eq!(sent.len(), 1);
        let payload = sent[0].to_string();
        assert!(payload.contains("Explain the prompt"));
        assert!(!payload.contains("PRIVATE_"), "{provider}");
        assert!(sent[0].get("tools").is_none() && sent[0].get("tool_choice").is_none());
        let (res, sent) = remote_turn(provider, "chat", vec![call]);
        assert!(
            res.unwrap_err().to_string().contains("No tools ran"),
            "{provider}"
        );
        assert_eq!(sent.len(), 1);
    }
}
#[test]
fn focused_schema_expands_only_after_discovery_and_keeps_plan_read_only() {
    for provider in ["anthropic", "openai", "custom"] {
        let (call, answer) = wire(provider);
        let (res, sent) = remote_turn(provider, "focused", vec![call, answer.clone()]);
        let turn = res.unwrap();
        assert_eq!(turn.traces.len(), 1);
        assert!(turn.traces[0].ok);
        assert_eq!(sent.len(), 2);
        let initial = sent[0]["tools"].as_array().unwrap();
        let expanded = sent[1]["tools"].as_array().unwrap();
        assert!(initial.len() < expanded.len());
        assert!(sent[0]["tools"].to_string().contains("discover_tools"));
        assert!(!expanded
            .iter()
            .any(|t| t["name"] == "edit_file" || t["function"]["name"] == "edit_file"));
        let (_, full) = remote_turn(provider, "all", vec![answer]);
        assert_eq!(full[0]["tools"], sent[1]["tools"]);
    }
}
