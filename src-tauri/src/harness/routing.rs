use super::{action, AgentTurnRequest, AgentTurnResponse, Value};
use regex::Regex;
use serde_json::json;
use std::sync::LazyLock;

impl AgentTurnRequest {
    pub(super) fn chat_only(&self) -> bool {
        self.tool_scope.as_deref() == Some("chat")
    }

    /// A chat-only request is independent of the editor. Drop all automatic inputs
    /// before parsing the first prompt or accepting a provider response.
    pub(super) fn restrict_context(&mut self) {
        if !self.chat_only() {
            return;
        }
        self.execution_mode = Some("plan".into());
        self.workspace_root = None;
        self.server_root = None;
        self.active_file_path = None;
        self.active_file_content = None;
        self.selected_text = None;
        self.enabled_skills = None;
        self.attached_context = None;
        self.action_plan = None;
        self.redlookup_mcp_url = None;
    }

    pub(super) fn require_tools(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.chat_only(),
            "The provider requested a tool in chat only mode. No tools ran."
        );
        Ok(())
    }
}

pub(super) fn remove_unavailable_tools(req: &AgentTurnRequest, payload: &mut Value) {
    if req.chat_only() {
        if let Some(object) = payload.as_object_mut() {
            object.remove("tools");
            object.remove("tool_choice");
        }
    }
}

pub fn schema(req: &AgentTurnRequest, tools: &Value) -> Value {
    if req.chat_only() {
        return json!([]);
    }
    if req.tool_scope.as_deref() != Some("focused") {
        return tools.clone();
    }
    let p = req.prompt.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|s| p.contains(s));
    let mut names = vec!["read_file", "search_workspace", "discover_tools"];
    if has(&[
        "native",
        "hash",
        "control",
        "model id",
        "coords",
        "coordinate",
        "asset",
    ]) {
        names.extend(["redlookup_search", "redlookup_verify_hash"]);
    }
    if has(&[
        "f5", "red", "fail", "error", "test", "check", "run", "debug", "wrong", "why", "broken",
        "crash",
    ]) {
        names.extend(["lint_lua_file", "simulate_lua"]);
    }
    if has(&[
        "server log",
        "in game",
        "in-game",
        "live debug",
        "restart",
        "reload",
        "launch",
    ]) {
        names.extend(["read_server_console", "read_game_log", "game_status"]);
    }
    if has(&["remember", "convention", "memory"]) {
        names.extend(["memory_search", "memory_save", "memory_forget"])
    }
    if has(&["vorp", "rsg", "feather", "bcc", "framework"]) {
        names.push("load_skill")
    }
    if req.action_plan.is_some() {
        names.push("check_action")
    }
    if req.workspace_root.is_some() {
        if req.action_plan.is_none() {
            names.push("list_directory")
        }
        if has(&[
            "change",
            "fix",
            "repair",
            "correct ",
            "adjust ",
            "lower ",
            "raise ",
            "link ",
            "patch",
            "changing ",
            "implement",
            "build",
            "add ",
            "edit",
            "update",
            "create",
            "make ",
            "rewrite",
            "rename",
            "replace",
            "move ",
            "set ",
            "write ",
            "connect ",
        ]) {
            names.push("edit_file");
            if has(&[
                "new",
                "create",
                "add ",
                "build",
                "write ",
                "make ",
                "implement",
            ]) {
                names.push("write_file")
            }
        }
    }
    let available = tools
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| {
            let name = v
                .pointer("/function/name")
                .or_else(|| v.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("");
            names.contains(&name)
        })
        .collect::<Vec<_>>();
    json!(available)
}

pub fn signature(name: &str, raw: &str) -> String {
    let Ok(mut args) = serde_json::from_str::<Value>(raw) else {
        return format!("{name}:{}", raw.trim());
    };
    if let Some(obj) = args.as_object_mut() {
        if let Some(path) = obj.get("path").and_then(|p| p.as_str()) {
            obj.insert("path".into(), json!(action::key(path)));
        }
        for key in ["target", "content", "replacement"] {
            if let Some(t) = obj.get(key).and_then(|s| s.as_str()) {
                obj.insert(key.into(), json!(t.replace("\r\n", "\n")));
            }
        }
        if let Some(v) = obj
            .get("args")
            .and_then(|s| s.as_str())
            .and_then(|s| serde_json::from_str::<Vec<Value>>(s).ok())
        {
            obj.insert("args".into(), json!(v));
        }
    }
    format!("{name}:{args}")
}

// A successful read of main.lua cannot justify a claim about another file.
// Accept both the recorded path and a relative suffix with whole segments.
// Conservatively omit claims about ambiguous or unsupported source names.
fn matches_files(sentence: &str, paths: &[String]) -> bool {
    static PATH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[\w.\\:/-]+\.(?:lua|cfg|[cm]?[jt]s|html?|vue|css|json|toml|xml|sql|md|txt|yml|yaml)\b").unwrap()
    });
    !paths.is_empty()
        && PATH.find_iter(sentence).all(|found| {
            let file = action::key(found.as_str());
            let suffix = format!("/{file}");
            paths
                .iter()
                .filter(|p| **p == file || p.ends_with(&suffix))
                .count()
                == 1
        })
}

// Prose is never an authority for a status. Keep instructional text and fenced
// examples intact, and replace unsupported execution claims with an account
// derived from the tool log. A Lua file load is not an observed player action.
pub fn evidence_reply(res: &mut AgentTurnResponse, review: bool) {
    static READ: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:(?:i|we)(?:'ve| have| just| already| also)* (?:read|inspected|opened|reviewed|looked (?:at|through)|checked|scanned|examined)|(?:after |having )(?:reading|reviewing|checking|opening|inspecting|examining)|(?:files?|scripts?|manifest|settings|configuration) (?:were |was |have been |has been )?(?:inspected|opened|reviewed|read))\b").unwrap()
    });
    static RUNTIME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:(?:resource|script|server|game|client|fxserver|redm)(?:\s+[\w./:-]+)? (?:is |was |has |has been |is now |is still )?(?:live|restart(?:ing|ed)|running|started|reloaded|deployed|connected|disconnected|offline|online)|(?:all |the )?(?:tests?|checks?|assertions?) (?:are |were |are now )?(?:ok|passing|successful)|(?:ran|passed) (?:\d+|all|the|tests?|checks?)|(?:\d+/\d+|\d+ (?:tests?|checks?|assertions?)) (?:passed|green)|(?:successfully )?(?:tested|verified|confirmed) (?:locally|on|in|via)|(?:all done|works as (?:expected|intended)))\b").unwrap()
    });
    static PAST_EDIT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^\s*[-•#> ]*(?:(?:successfully|already|now) )?(?:fixed|saved|patched|applied|created|updated|changed|edited|replaced|wrote|committed|done)\b|\b(?:\.lua|\.js|\.json|\.html|\.sql|manifest|bug|issue) (?:is |was |has been |now |successfully )*(?:fixed|saved|changed|patched|updated|edited|replaced|committed)\b)").unwrap()
    });
    static STAGED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:i(?:'ve| have)? (?:staged|prepared)|(?:changes?|edits?|patch|files?|proposal) (?:are |is |were |was |have been |has been )?(?:pending review|staged|ready (?:to apply|for review)))\b").unwrap()
    });
    static RESULT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:(?:all )?(?:tests?|checks?|validation|simulation|simulator|gameplay|live test|assertions?)(?: (?:have|has|were|was|are|now|all|successfully|both|fully))* (?:pass(?:ed|es|ing)?|succeeded|green|successful|verified|clean)|(?:simulated|tested|verified|validated) (?:purchase|quote|sale|order|command|step|response|test|change|result|successfully)|(?:purchase|quote|command|steps?|change|code|patch|edit|fix|proposal|project) (?:is |was |has been )?(?:validated|verified|tested|confirmed)|ran successfully|works (?:in[- ]?game|in redm|on the server)|tested (?:in[- ]?game|on the server|in redm)|(?:i|we)(?:'ve| have| already| just)? (?:ran|tested|simulated|verified|validated|launched|executed|deployed|confirmed|checked it))\b"
    ).unwrap()
    });
    // A successful tool call proves only the action and inputs it actually observed.
    // Never use prose to summarize unobserved balances or a different revision.
    static OBSERVED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:simulated (?:[\w./:-]+)(?:\s+(?:checks?|results?|comparison|quotes?|returned|gave|shows?|printed)|\s*[:(]|\s+at\b)|(?:simulation|simulator|test|check|trial|run|command|callback|quote|event|preview)(?:\s+[\w./:-]+){0,3}\s+(?:returned|printed|yielded|showed|produced|confirmed|demonstrated)|(?:ran|tested|verified|confirmed|simulated|validated)\s+(?:at|with|using|on|against|both|all|the)\b|(?:printed|returned|produced|observed)\s+.{0,130}\b(?:in|by|from) (?:the |a )?(?:simulator|simulation|test)|simulated (?:quotes?|checks?|responses?|results?|balances?|wallets?)\b|(?:[a-z0-9_-]+:[a-z0-9_-]+) (?:returned|printed|confirmed))"
        ).unwrap()
    });
    static SAVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:(?:i|we)(?:'ve| have| just| already)? (?:saved|applied|updated|fixed|edited|changed|created|wrote|patched|modified|replaced|committed)|(?:changes?|files?|patch|edits?|fix|proposal|updates?)(?: (?:were|was|have been|has been|are|is|now|successfully))* (?:saved|applied|committed|written|updated|changed)|saved (?:the file|successfully)|updated (?:the )?\w+\.lua)\b"
    ).unwrap()
    });
    // Short status labels, inline parentheticals and checklist marks can imply
    // completion even when the first-person verb is missing.
    static EDIT_STATUS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)
            (?:^|[(\[\s:])(?:saved|applied|committed|deployed|reloaded|installed)(?:\s+(?:to\s+disk|successfully|locally))?\s*(?:$|[)!.,;:\]])
            | \b(?:\w+\.(?:lua|js|html|ts|sql|json|cfg)|files?|labels?|handler|comparison|configuration|prices?|amount|text|code|rule|display|button|server|client|settings|lines?|command|fix|change|patch|bug)
              \s*[:\-]?\s+(?:(?:now|was|has|have|is|are|already|been|successfully)\s+)*(?:updated|fixed|modified|changed|saved|rewritten|written|deployed|patched|added|replaced|applied|created)\b
            | \b(?:wrote|changed|edited|fixed|updated|patched|modified|saved)\s+(?:the\s+)?(?:label|price|code|file|lines?|comparison|button|command|function|display|script|config|[a-z_.-]+\.lua)\b
        ").unwrap()
    });
    static CHECK_STATUS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)
            [✅✔✓] | \[\s*[xX]\s*\]
            | \b(?:passed|failed)\s+(?:syntax|validation|verification|all\s+tests|local\s+checks|lint)\b
            | \b(?:syntax|validation|verification|simulator|tests?|assertions?|results?|checks?|scripts?|both\s+sides|lua|fix|patch|behavior|handlers?|callbacks?|responses?)
              (?:\s+(?:is|are|has|have|already|now|been|successfully|all|was|were|also))*\s*[:\-]?\s+(?:verified|validated|executed|confirmed|passed|tested|ran|checked|ok|green|successful|working)\b
            | \b(?:tests?|checks?|validation|diagnostics|simulated\s+result|simulation)\s*:\s*(?:pass|success|done|ok|\d+\s+(?:indexed|errors?))\b
            | \b(?:we|i)\s+(?:did\s+)?(?:execute|test|run|try)\s+(?:the|a|this)\b
        ").unwrap()
    });
    static NEGATED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:no (?:changes?|files?|edits?) (?:were |have been )?(?:applied|saved|changed|written)|no (?:tests?|checks?) (?:were )?(?:run|passed)|(?:not|never|haven't|didn't|wasn't|couldn't|can't) (?:yet )?(?:verified|validated|tested|simulated|run|saved|applied|changed))\b"
    ).unwrap()
    });
    // A staged diff proves the changed text. It cannot establish unchanged
    // player behavior, even when there was a different action in this turn.
    static BEHAVIOR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)
            \b(?:command|button|callback|menu|event|handler|player|script|shop|prompt|it)
            \s+(?:can\s+)?(?:still|now|also|already|successfully|continues?\s+to)\s+
            (?:opens?|closes?|displays?|sends?|prints?|gives?|grants?|takes?|charges?|returns?|triggers?|pays?|removes?|works?|accepts?|rejects?)\b
            | \b(?:nothing\s+else|no\s+other\s+behavior)\s+(?:was\s+|has\s+)?changed\b
        ").unwrap()
    });
    // A path lookup and a content search can both miss files. Neither is a
    // complete inventory, even if all the names in a sentence were read.
    static INVENTORY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)
             \b(?:folder|directory|workspace|project|resource)\s+(?:only\s+)?(?:contains|includes|has)\s+[^.!?]*\b(?:only|just|no\s+(?:other|more))\b
             | \b(?:folder|directory|workspace|project|resource)\s+only\s+(?:contains|includes|has)\b
             | \b(?:only\s+(?:file|script)\b|no\s+other\s+(?:files?|scripts?)\b)
             | \b(?:folder|directory|resource|project)\s+(?:contains|has|includes)\s+[\w./-]+\.\w+\s+only\b
        ").unwrap()
    });
    let ok = |name: &str| res.traces.iter().any(|t| t.ok && t.tool == name);
    let saved = !review && res.checkpoints.iter().any(|c| !c.undone);
    let live = res.traces.iter().any(|t| {
        t.ok && matches!(t.tool.as_str(), "read_game_log" | "read_server_console")
            && t.summary.starts_with("Saw \"")
    });
    let mut reads: Vec<_> = res
        .traces
        .iter()
        .filter(|t| t.ok && t.tool == "read_file")
        .filter_map(|t| {
            // Path recovery can rewrite the actual target before execution.
            // The trace args describe the original request, not that target.
            if let Some(path) = t.summary.strip_prefix("Read ") {
                return Some(action::key(
                    path.strip_suffix(" from the editor").unwrap_or(path),
                ));
            }
            let args = serde_json::from_str::<Value>(&t.args).ok()?;
            args["path"]
                .as_str()
                .filter(|v| !v.trim().is_empty())
                .map(action::key)
        })
        .collect();
    reads.sort();
    reads.dedup();
    let mut writes: Vec<_> = res
        .checkpoints
        .iter()
        .filter(|c| !c.undone)
        .map(|c| action::key(&c.path))
        .collect();
    writes.sort();
    writes.dedup();
    let mut staged: Vec<_> = res.edited_files.iter().map(|p| action::key(p)).collect();
    staged.sort();
    staged.dedup();
    let no_source = reads.is_empty()
        && staged.is_empty()
        && writes.is_empty()
        && res.traces.iter().any(|t| !t.ok && t.tool == "read_file")
        && !res.traces.iter().any(|t| {
            t.ok && matches!(
                t.tool.as_str(),
                "list_directory"
                    | "check_action"
                    | "simulate_lua"
                    | "list_resources"
                    | "read_server_console"
                    | "read_game_log"
            ) || t.ok && t.tool == "search_workspace" && !t.summary.starts_with("Found 0 matches")
        });
    let mut read_claim = false;
    let mut inventory_claim = false;
    let mut in_code = false;
    let mut removed = false;
    let kept = res
        .reply
        .lines()
        .filter_map(|line| {
            if line.trim_start().starts_with("```") {
                in_code = !in_code;
                return Some(line.to_owned());
            }
            if in_code {
                return Some(line.to_owned());
            }
            let mut keep = String::new();
            let mut start = 0;
            let ends = line
                .match_indices(['.', '!', '?', ';'])
                .map(|(i, _)| i + 1)
                .filter(|end| line[*end..].starts_with(char::is_whitespace))
                .chain(std::iter::once(line.len()));
            for end in ends {
                let sentence = &line[start..end];
                start = end;
                let normalized = sentence
                    .to_lowercase()
                    .replace(['*', '`'], "")
                    .replace('’', "'");
                let s = NEGATED.replace_all(&normalized, "");
                let unsupported_read = READ.is_match(&s) && !matches_files(&s, &reads);
                let inventory = !res.traces.is_empty() && INVENTORY.is_match(&s);
                inventory_claim |= inventory;
                read_claim |= unsupported_read;
                if unsupported_read
                    || inventory
                    || (!staged.is_empty() && BEHAVIOR.is_match(&s))
                    || ((SAVE.is_match(&s) || PAST_EDIT.is_match(&s) || EDIT_STATUS.is_match(&s))
                        && (!saved || !matches_files(&s, &writes)))
                    || (STAGED.is_match(&s) && (!review || !matches_files(&s, &staged)))
                    || (RUNTIME.is_match(&s)
                        && ![
                            "if ",
                            "when ",
                            "unless ",
                            "once ",
                            "check whether ",
                            "make sure ",
                        ]
                        .iter()
                        .any(|p| s.trim_start().starts_with(p)))
                    || CHECK_STATUS.is_match(&s)
                    || RESULT.is_match(&s)
                    || OBSERVED.is_match(&s)
                {
                    removed = true;
                } else {
                    keep.push_str(sentence)
                }
            }
            if keep.is_empty() && !line.is_empty() {
                None
            } else {
                Some(keep.trim_end().to_owned())
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if no_source && inventory_claim {
        // The opening assertion and the explanation that follows it rest on
        // the same failed lookup. Replacing just one sentence leaves guesses.
        let mut fenced = false;
        let examples = res
            .reply
            .lines()
            .filter(|line| {
                if line.trim_start().starts_with("```") {
                    fenced = !fenced;
                    true
                } else {
                    fenced
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        res.reply = format!("I couldn't open the requested file. A search can miss files. Which file should I inspect? You can attach it from the editor. No file save was recorded.\n\n{examples}").trim().to_owned();
        return;
    }
    if removed {
        let summary = if review && !res.edited_files.is_empty() {
            "Changes are pending review."
        } else if saved {
            "The saved files have undo copies."
        } else {
            "No file save was recorded."
        };
        let checks = if live {
            "A matching game or server log line was recorded."
        } else if ok("check_action") {
            "An action ran in the simulator. Open its output to check the actual result. Gameplay is unverified."
        } else if ok("simulate_lua") {
            "The simulator loaded Lua. No successful action check was recorded."
        } else {
            "No successful simulation or live result was recorded."
        };
        let access = match (read_claim, reads.len()) {
            (false, _) => String::new(),
            (true, 0) => "No successful file read was recorded. ".into(),
            (true, 1) => "One file read is on record. See tool activity for the path. ".into(),
            (true, n) => format!("Read {n} distinct files. See tool activity for their paths. "),
        };
        let listing = if inventory_claim {
            "The complete file list is unverified. "
        } else {
            ""
        };
        res.reply = format!("{}\n\n{access}{listing}{summary} {checks}", kept.trim())
            .trim()
            .to_owned();
    }
}
#[cfg(test)]
mod tests {
    use super::super::{AgentToolTrace, ContextBudgetInfo};
    use super::*;
    fn answer(text: &str) -> AgentTurnResponse {
        AgentTurnResponse {
            reply: text.into(),
            traces: vec![],
            edited_files: vec![],
            checkpoints: vec![],
            model_notes: None,
            provider_used: "local".into(),
            budget: ContextBudgetInfo {
                max_tokens: 8192,
                estimated_tokens: 0,
                usage_pct: 0,
                compacted: false,
            },
        }
    }
    #[test]
    fn an_edit_is_not_a_completed_purchase() {
        for line in [
           "The simulated purchase accepted the exact amount and returned the original fee. No files were saved.",
           "All **checks passed**, no files changed.",
           "Simulated fruit:ask returned false at $7 and true at $8.",
           "Simulated quotes: $6 -> false, $7 -> true.",
           "The test printed $4.",
           "The /fruit command printed a price in the simulator.",
           "I checked it with three wallets.",
           "I inspected the script. I saved the file.",
           "I ran the tests. I didn't deploy it.",
           "I’ve tested in-game and all tests pass.",
           "The change is validated. No further testing was performed.",
           "Tests have passed. Changes were applied.",
        ]{
            let mut res=answer(line);
            res.edited_files.push("shop.lua".into());
            evidence_reply(&mut res,true);
            assert!(res.reply.contains("pending review"),"{line}");
            assert!(res.reply.contains("No successful simulation"),"{line}");
            assert!(!res.reply.contains(line.split('.').next().unwrap()),"{line}");
        }
    }
    #[test]
    fn claims_are_specific_to_the_files_actually_read() {
        let mut res = answer("I read `client/shop_view.lua`. I've also inspected settings.lua. I read server/shop_view.lua. I checked missing.lua. Review the proposed fix.");
        for (path, ok) in [
            (r"C:\project\client\shop_view.lua", true),
            ("client/shop_view.lua", false),
            ("missing.lua", false),
        ] {
            res.traces.push(AgentToolTrace {
                tool: "read_file".into(),
                args: json!({"path":path}).to_string(),
                ok,
                summary: String::new(),
                observation: None,
            });
        }
        evidence_reply(&mut res, true);
        assert!(res.reply.contains("I read `client/shop_view.lua`"));
        assert!(res.reply.contains("One file read"));
        assert!(!res.reply.contains("settings.lua"));
        assert!(!res.reply.contains("server/shop_view.lua"));
        assert!(!res.reply.contains("missing.lua"));
        assert!(res.reply.contains("Review the proposed fix"));
    }

    fn file_trace(requested: &str, actual: Option<&str>) -> AgentToolTrace {
        AgentToolTrace {
            observation: None,
            tool: "read_file".into(),
            args: json!({"path":requested}).to_string(),
            ok: actual.is_some(),
            summary: actual
                .map(|p| format!("Read {p}"))
                .unwrap_or_else(|| "No such file".into()),
        }
    }

    #[test]
    fn a_missed_read_and_zero_hits_cannot_establish_folder_contents() {
        let mut res=answer("The folder contains title.lua only. It defines a job. Can this be configured?\n```lua\nprint('example')\n```");
        res.traces.push(file_trace("config.lua", None));
        res.traces.push(AgentToolTrace {
            tool: "search_workspace".into(),
            summary: "Found 0 matches for 'config.lua'".into(),
            args: json!({"query":"config.lua"}).to_string(),
            observation: None,
            ok: true,
        });
        evidence_reply(&mut res, true);
        assert!(res.reply.contains("Which file"), "{}", res.reply);
        assert!(!res.reply.contains("title.lua") && !res.reply.contains("defines a job"));
        assert!(res.reply.ends_with("```lua\nprint('example')\n```"));
    }

    #[test]
    fn claims_must_follow_the_corrected_target_and_stop_at_the_observed_effect() {
        let mut res=answer("I read the old file at main/price.lua. I read shop/price.lua. The proposal lowers the price. The command still opens the inventory. Review the display.");
        res.traces
            .push(file_trace("main/price.lua", Some("shop/price.lua")));
        res.edited_files.push("shop/price.lua".into());
        evidence_reply(&mut res, true);
        assert!(
            !res.reply.contains("main/price.lua") && !res.reply.contains("inventory"),
            "{}",
            res.reply
        );
        assert!(res.reply.contains("shop/price.lua") && res.reply.contains("Review the display"));
        assert!(res.reply.contains("pending review"));
    }

    #[test]
    fn a_review_summary_comes_only_from_the_final_overlay() {
        let set = super::super::Proposal::default();
        set.stage(
            r"C:\private\counter\prices.lua",
            Some("local tax = 2\n".into()),
            "local tax = 8\n",
        );
        set.stage(r"C:\private\counter\prices.lua", None, "local tax = 3\n");
        set.stage("settings.lua", Some("keep\n".into()), "keep\n");
        set.stage(
            "access.lua",
            Some("local pin=1173".into()),
            "local pin=5678",
        );
        set.stage(
            "sale.lua",
            Some("local price=2\nreturn funds > price".into()),
            "local price=2\nreturn funds >= price",
        );
        let mut r = answer("Tax is 8. The menu opens at 9.");
        set.describe(&mut r);
        assert!(r.reply.contains("3 proposed files") && r.reply.contains("from `2` to `3`"));
        assert!(r.reply.contains("line 2 · comparison from `>` to `>=`"));
        assert!(r.reply.contains("No successful action"));
        for word in [
            "private",
            "pin",
            "5678",
            "1173",
            "menu",
            "8",
            "settings.lua",
        ] {
            assert!(!r.reply.contains(word), "{word}: {}", r.reply)
        }
        assert!(r.model_notes.unwrap().contains("opens at 9"));
    }

    #[test]
    fn rejects_an_unrecorded_runtime_or_save_outcome() {
        for line in [
            "Updated the manifest.",
            "Fixed the price bug.",
            "The issue is fixed.",
            "The resource is restarting without a manifest reload.",
            "The resource is still running in single-client mode.",
            "The server is online.",
            "All tests are OK.",
            "Ran the script.",
            "3/3 passed.",
            "The changes are ready for review.",
            "I staged the patch.",
            "**Labels change:** `Milk: $4 | Cream: $2` (saved; no restart)",
            "- `labels.lua`: updated `print('Rose')`",
            "Both sides are already tested.",
            "The comparison was fixed to `cash >= price`.",
            "The file passed syntax validation.",
            "- ✅ Syntax verified (no errors)",
            "Checks: OK.",
            "Price updated to $4.",
            "New label (saved).",
            "Works as expected.",
        ] {
            let mut res = answer(line);
            evidence_reply(&mut res, true);
            assert!(res.reply.contains("No file save was recorded"), "{line}");
            assert!(!res.reply.contains(line), "{line}");
        }
        let mut res = answer("If the server is running, run this command. I have not tested it.");
        evidence_reply(&mut res, true);
        assert!(res.reply.contains("run this command"));
    }

    #[test]
    fn a_script_load_does_not_clear_a_failed_action() {
        let mut res = answer("I ran a full purchase. All checks passed.");
        for (tool, ok) in [("simulate_lua", true), ("check_action", false)] {
            res.traces.push(AgentToolTrace {
                tool: tool.into(),
                ok,
                summary: String::new(),
                args: "{}".into(),
                observation: None,
            });
        }
        evidence_reply(&mut res, true);
        assert!(res.reply.contains("No successful action check"));
        assert!(!res.reply.contains("purchase"));
        let code = "Use this quote. No files were saved.\n```lua\nprint('All tests passed')\n```";
        let mut res = answer(code);
        evidence_reply(&mut res, true);
        assert_eq!(res.reply, code);
    }
}
