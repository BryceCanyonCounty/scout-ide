//! OpenAI's Responses API tool loop.
//!
//! OpenAI's current models only do tool calling through `/v1/responses`, so the `openai`
//! provider runs here instead of the Chat Completions loop the other providers share.
//!
//! The loop is stateless (`store: false`): nothing is kept on OpenAI's side between
//! steps. Each request replays the conversation so far, and every item the model returned
//! (reasoning items included) goes back exactly as it arrived, followed by the tool
//! results.

use super::*;

const ENDPOINT: &str = "https://api.openai.com/v1/responses";

/// What one response asked for.
#[derive(Debug, Default, PartialEq)]
pub(super) struct ParsedOutput {
    pub text: String,
    /// (call_id, name, arguments as a JSON string)
    pub calls: Vec<(String, String, String)>,
    pub refused: bool,
}

pub(super) fn parse_output(response: &Value) -> ParsedOutput {
    let mut parsed = ParsedOutput::default();
    let items = response
        .get("output")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for item in items {
        match item.get("type").and_then(|v| v.as_str()).unwrap_or("") {
            "function_call" => {
                let field = |name: &str| {
                    item.get(name)
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string()
                };
                let args = field("arguments");
                parsed.calls.push((
                    field("call_id"),
                    field("name"),
                    if args.trim().is_empty() { "{}".into() } else { args },
                ));
            }
            "message" => {
                let parts = item
                    .get("content")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                for part in parts {
                    match part.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                        "output_text" => {
                            if let Some(text) = part.get("text").and_then(|v| v.as_str()) {
                                if !parsed.text.is_empty() {
                                    parsed.text.push_str("\n\n");
                                }
                                parsed.text.push_str(text);
                            }
                        }
                        "refusal" => parsed.refused = true,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    parsed
}

/// Responses takes function tools flat, not nested under `function`.
fn tool_definitions(read_only: bool, allow_subagent: bool) -> Value {
    Value::Array(
        tool_specs(read_only, allow_subagent)
            .into_iter()
            .map(|(name, description, parameters)| {
                json!({
                    "type": "function",
                    "name": name,
                    "description": description,
                    "parameters": parameters,
                    // Scout's tool schemas have optional fields, which strict mode forbids.
                    "strict": false,
                })
            })
            .collect(),
    )
}

/// Shorten bulky tool results from earlier steps; the most recent ones stay whole.
pub(super) fn mask_old_outputs(input: &mut [Value], keep_recent: usize) {
    let output_positions: Vec<usize> = input
        .iter()
        .enumerate()
        .filter(|(_, item)| item.get("type").and_then(|v| v.as_str()) == Some("function_call_output"))
        .map(|(i, _)| i)
        .collect();
    let older = output_positions.len().saturating_sub(keep_recent);
    for &i in output_positions.iter().take(older) {
        let Some(text) = input[i].get("output").and_then(|v| v.as_str()) else { continue };
        if text.len() > 650 {
            let preview: String = text.chars().take(280).collect();
            let omitted = text.chars().count().saturating_sub(280);
            input[i]["output"] = Value::String(format!(
                "{preview}...\n[Scout Context Mask: {omitted} chars omitted from earlier step]"
            ));
        }
    }
}

fn post(api_key: &str, payload: &Value) -> std::result::Result<Value, ProviderHttpError> {
    let resp = ureq::post(ENDPOINT)
        // Reasoning models can take minutes on a hard step.
        .timeout(Duration::from_secs(300))
        .set("Content-Type", "application/json")
        .set("Authorization", &format!("Bearer {api_key}"))
        .send_json(payload.clone())
        .map_err(|e| provider_http_error("openai", ENDPOINT, e))?;
    resp.into_json().map_err(|e| ProviderHttpError {
        status: 0,
        message: format!("OpenAI sent a reply Scout could not read: {e}"),
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_openai_responses_loop(
    req: &AgentTurnRequest,
    system_prompt: &str,
    history: &[AgentMessage],
    budget: ContextBudgetInfo,
    services: &HarnessServices,
    on_event: &(dyn Fn(AgentStreamEvent) + Send + Sync),
    is_subagent: bool,
    max_steps: usize,
) -> Result<AgentTurnResponse> {
    let api_key = req
        .api_key
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("API key required for openai. Paste your BYOK key in the Agent settings."))?;

    let read_only = is_subagent || req.execution_mode.as_deref() == Some("plan");
    let tools = tool_definitions(read_only, !is_subagent);
    let deep_think = req.thinking_mode.as_deref() == Some("deep");
    let provider_label = format!("openai ({})", req.model);

    let mut input: Vec<Value> = history
        .iter()
        .map(|msg| json!({ "role": msg.role, "content": msg.content }))
        .collect();
    input.push(json!({ "role": "user", "content": build_user_context(req) }));

    let mut traces = Vec::new();
    let mut edited_files = Vec::new();
    let mut checkpoints = Vec::new();
    let mut guard = RepeatGuard::default();
    let mut budget = budget;
    // Earlier turns sit before this turn's request, which is the last item so far.
    let mut history_range = (0usize, input.len() - 1);
    let fixed_tokens =
        estimate_value_tokens(&Value::String(system_prompt.to_string())) + estimate_value_tokens(&tools);
    let limit = request_limit(&req.provider, 0);
    let mut overflow_retried = false;
    // Deep thinking asks for more reasoning. Not every model accepts the setting, so it is
    // dropped for the rest of the turn the first time a model turns it down.
    let mut send_effort = deep_think;

    // Ends the turn when a model call fails or the user presses Stop. Whatever Scout already
    // did (steps run, files changed, undo copies) is always handed back, so open files reload
    // and every change can still be undone.
    macro_rules! end_early {
        ($msg:expr) => {{
            let msg: String = $msg;
            if services.cancel.load(Ordering::Relaxed) {
                return Ok(stopped_turn(None, traces, edited_files, checkpoints, budget, provider_label));
            }
            if traces.is_empty() {
                return Err(anyhow!(msg));
            }
            return Ok(stopped_turn(Some(msg), traces, edited_files, checkpoints, budget, provider_label))
        }};
    }

    let send = |payload: &Value| -> std::result::Result<Value, ProviderHttpError> {
        let (key, body) = (api_key.to_string(), payload.clone());
        run_cancellable(&services.cancel, move || post(&key, &body)).unwrap_or_else(|| {
            Err(ProviderHttpError {
                status: 0,
                message: "The model stopped answering part-way through.".into(),
            })
        })
    };

    for step in 0..max_steps {
        if services.cancel.load(Ordering::Relaxed) {
            end_early!(String::new());
        }
        mask_old_outputs(&mut input, 4);
        let fit = fit_request(&mut input, &mut history_range, fixed_tokens, limit, false);
        note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);

        on_event(AgentStreamEvent {
            kind: "status".into(),
            message: if step == 0 { "Thinking…".to_string() } else { format!("Thinking… (step {})", step + 1) },
            tool: None,
            ok: None,
        });

        // No temperature or top_p: OpenAI's current models reject them here.
        let mut payload = json!({
            "model": req.model,
            "instructions": system_prompt,
            "input": input,
            "tools": tools,
            "store": false,
        });
        if send_effort {
            payload["reasoning"] = json!({ "effort": "high" });
        }

        let response = match send(&payload) {
            Ok(v) => v,
            // Too long for the model after all: make more room once and try again.
            Err(err)
                if !overflow_retried && is_context_overflow(&err.message) && !services.cancel.load(Ordering::Relaxed) =>
            {
                overflow_retried = true;
                let fit = fit_request(&mut input, &mut history_range, fixed_tokens, limit * 3 / 4, true);
                note_fit(&fit, &mut budget, &req.provider, on_event, is_subagent);
                payload["input"] = json!(input);
                match send(&payload) {
                    Ok(v) => v,
                    Err(e) => end_early!(e.message),
                }
            }
            Err(err) if err.status == 400 && send_effort => {
                send_effort = false;
                payload.as_object_mut().map(|o| o.remove("reasoning"));
                match send(&payload) {
                    Ok(v) => v,
                    Err(e) => end_early!(e.message),
                }
            }
            Err(err) => end_early!(err.message),
        };

        if let Some(msg) = response.pointer("/error/message").and_then(|v| v.as_str()) {
            end_early!(format!("OpenAI could not finish the request: {msg}"));
        }

        let parsed = parse_output(&response);

        if parsed.calls.is_empty() {
            let mut reply = parsed.text;
            if parsed.refused && reply.trim().is_empty() {
                reply = "The model declined this request. Try rephrasing it, or switch models in Settings.".into();
            }
            if response.get("status").and_then(|v| v.as_str()) == Some("incomplete") {
                let reason = response
                    .pointer("/incomplete_details/reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                reply.push_str(if reason == "max_output_tokens" {
                    "\n\n_(Scout hit the length limit for one reply. Ask it to continue.)_"
                } else {
                    "\n\n_(The model stopped before finishing. Ask Scout to continue.)_"
                });
            }
            if reply.trim().is_empty() {
                end_early!("OpenAI sent back an empty reply.".to_string());
            }
            return Ok(AgentTurnResponse {
                reply,
                traces,
                edited_files,
                checkpoints,
                budget,
                provider_used: provider_label,
            });
        }

        // Everything the model returned goes back unchanged, in order, before the results.
        if let Some(items) = response.get("output").and_then(|v| v.as_array()) {
            input.extend(items.iter().cloned());
        }

        for (call_id, fn_name, fn_args_raw) in parsed.calls {
            on_event(AgentStreamEvent {
                kind: "tool_start".into(),
                message: format!("Running {}", fn_name),
                tool: Some(fn_name.clone()),
                ok: None,
            });

            let (tool_out, ok, summary) = run_tool_step(
                &mut guard,
                &fn_name,
                &fn_args_raw,
                req,
                services,
                on_event,
                read_only,
                is_subagent,
                &mut edited_files,
                &mut checkpoints,
            );

            on_event(AgentStreamEvent {
                kind: "tool_done".into(),
                message: summary.clone(),
                tool: Some(fn_name.clone()),
                ok: Some(ok),
            });

            traces.push(AgentToolTrace {
                tool: fn_name,
                args: fn_args_raw.chars().take(140).collect(),
                summary,
                ok,
            });

            input.push(json!({
                "type": "function_call_output",
                "call_id": call_id,
                "output": tool_out,
            }));
        }
    }

    Ok(AgentTurnResponse {
        reply: step_limit_reply(max_steps, edited_files.len()),
        traces,
        edited_files,
        checkpoints,
        budget,
        provider_used: provider_label,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tool_calls_and_text_from_a_response() {
        let response = json!({
            "status": "completed",
            "output": [
                { "id": "rs_1", "type": "reasoning", "summary": [], "encrypted_content": "abc" },
                { "id": "msg_1", "type": "message", "role": "assistant", "content": [
                    { "type": "output_text", "annotations": [], "text": "Looking that up." }
                ]},
                { "id": "fc_1", "type": "function_call", "call_id": "call_1", "name": "read_file",
                  "arguments": "{\"path\":\"client.lua\"}" },
                { "id": "fc_2", "type": "function_call", "call_id": "call_2", "name": "list_files", "arguments": "" }
            ]
        });
        let parsed = parse_output(&response);
        assert_eq!(parsed.text, "Looking that up.");
        assert!(!parsed.refused);
        assert_eq!(
            parsed.calls,
            vec![
                ("call_1".to_string(), "read_file".to_string(), "{\"path\":\"client.lua\"}".to_string()),
                ("call_2".to_string(), "list_files".to_string(), "{}".to_string()),
            ]
        );
    }

    #[test]
    fn notices_a_refusal() {
        let response = json!({ "output": [
            { "type": "message", "content": [{ "type": "refusal", "refusal": "No." }] }
        ]});
        let parsed = parse_output(&response);
        assert!(parsed.refused);
        assert!(parsed.text.is_empty() && parsed.calls.is_empty());
    }

    #[test]
    fn tools_are_flat_for_responses() {
        let tools = tool_definitions(true, false);
        let first = &tools.as_array().expect("tool list")[0];
        assert_eq!(first["type"], "function");
        assert!(first["name"].is_string());
        assert!(first["parameters"].is_object());
        assert!(first.get("function").is_none());
    }

    #[test]
    fn only_old_tool_results_are_shortened() {
        let long = "x".repeat(2000);
        let mut input: Vec<Value> = vec![json!({ "role": "user", "content": long.clone() })];
        for i in 0..6 {
            input.push(json!({ "type": "function_call", "call_id": format!("c{i}"), "name": "t", "arguments": "{}" }));
            input.push(json!({ "type": "function_call_output", "call_id": format!("c{i}"), "output": long.clone() }));
        }
        mask_old_outputs(&mut input, 4);
        let lens: Vec<usize> = input
            .iter()
            .filter(|i| i["type"] == "function_call_output")
            .map(|i| i["output"].as_str().unwrap().len())
            .collect();
        assert!(lens[0] < 400 && lens[1] < 400);
        assert!(lens[2..].iter().all(|&n| n == 2000));
        assert_eq!(input[0]["content"].as_str().unwrap().len(), 2000);
    }
}
