//! A check uses the IDE's selected manifest order. The model cannot supply source files or an oracle.
use super::{
    paths::{resolve_in_workspace, Access},
    read_text_file, tool_err, AgentTurnRequest, HarnessServices,
};
use crate::hmr::{
    scenario::{Action, Scenario, Script},
    simulator::run_scenario,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, path::Path};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ActionPlan {
    pub client: Vec<String>,
    pub server: Vec<String>,
    pub manifest: String,
    pub revision: String,
    #[serde(default)]
    pub buffers: HashMap<String, String>,
    #[serde(default)]
    pub versions: HashMap<String, String>,
}

pub fn key(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect::<Vec<_>>()
        .join("/")
        .to_lowercase()
}

pub(super) fn revision(text: &str) -> String {
    let (mut a, mut b, mut n) = (2166136261u32, 5381u32, 0usize);
    for value in text.encode_utf16() {
        a = (a ^ u32::from(value)).wrapping_mul(16777619);
        b = b.wrapping_mul(33) ^ u32::from(value);
        n += 1;
    }
    format!("{n}.{a}.{b}")
}

pub fn buffer<'a>(req: &'a AgentTurnRequest, path: &Path) -> Option<&'a str> {
    let root = Path::new(req.workspace_root.as_deref()?);
    let item = key(&path.strip_prefix(root).ok()?.to_string_lossy());
    req.action_plan
        .as_ref()?
        .buffers
        .iter()
        .find(|(p, _)| key(p) == item)
        .map(|(_, s)| s.as_str())
}

fn check(
    req: &AgentTurnRequest,
    services: &HarnessServices,
    args: &Value,
) -> Result<(String, bool, String), String> {
    let plan=req.action_plan.as_ref().ok_or_else(||"Select a resource and include Load order in the context to simulate a registered action.".to_string())?;
    let root = req
        .workspace_root
        .as_deref()
        .ok_or("Open a resource first.")?;
    let side = args["side"].as_str().unwrap_or("");
    let included = match side {
        "client" => &plan.client,
        "server" => &plan.server,
        _ => return Err("Choose client or server.".into()),
    };
    if included.is_empty() || included.len() > 256 {
        return Err("There is no bounded load order on this side.".into());
    }
    let kind = args["kind"].as_str().unwrap_or("");
    let name = args["name"].as_str().unwrap_or("");
    if !matches!(kind, "event" | "command" | "nui" | "startup")
        || name.len() > 160
        || kind != "startup" && name.is_empty()
    {
        return Err("Supply the kind and registered name of an action.".into());
    }
    let values = match &args["args"] {
        Value::String(s) if s.len() <= 4096 => {
            serde_json::from_str::<Vec<Value>>(s).map_err(|_| "Use a JSON array of arguments.")?
        }
        Value::Array(a) => a.clone(),
        Value::Null => vec![],
        _ => return Err("Use a JSON array of arguments.".into()),
    };
    if values.len() > 16 || json!(&values).to_string().len() > 4096 {
        return Err("Use at most 16 short arguments.".into());
    }
    let mut scripts = Vec::new();
    let mut bytes = 0;
    let mut digest = Sha256::new();
    let mut staged = false;
    for entry in std::iter::once(&plan.manifest).chain(included) {
        if !entry.to_lowercase().ends_with(".lua") {
            return Err("Only Lua files can run in the simulator.".into());
        }
        let path = resolve_in_workspace(Some(root), entry, Access::Read)?;
        let source = if let Some(buf) = buffer(req, &path) {
            buf.to_owned()
        } else {
            read_text_file(&path).map_err(|e| e.to_string())?
        };
        if plan
            .versions
            .get(entry)
            .is_some_and(|v| *v != revision(&source))
        {
            return Err(format!("{entry} changed since the load order was prepared. Refresh the project before testing."));
        }
        let code = if let Some(next) = services.proposal.as_ref().and_then(|s| s.get(&path)) {
            if entry == &plan.manifest && source != next {
                return Err("The proposed manifest changes the load order. Recheck the assembled resource before applying it.".into());
            }
            staged = true;
            next
        } else {
            source
        };
        bytes += code.len();
        if bytes > 4 * 1024 * 1024 {
            return Err("Choose a smaller resource for the simulator.".into());
        }
        digest.update((entry.len() as u64).to_le_bytes());
        digest.update(entry);
        digest.update((code.len() as u64).to_le_bytes());
        digest.update(&code);
        if entry != &plan.manifest {
            scripts.push(Script {
                path: entry.clone(),
                code,
            })
        }
    }
    let title = Path::new(root)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let task = Scenario {
        side: side.into(),
        scripts,
        actions: vec![Action {
            kind: kind.into(),
            name: name.into(),
            args: values,
            expect: Vec::new(),
        }],
        ..Default::default()
    };
    let result = run_scenario(&title, task, Some(&services.redlookup));
    let loaded = result.evidence.as_ref().map(|e| &e.loaded);
    // The resource can print, send events and query storage at startup. None
    // of those effects prove what a particular player action did.
    let action = result
        .evidence
        .as_ref()
        .and_then(|e| e.observations.get(e.action_start?..));
    let events = action.map(|rows| {
        rows.iter()
            .filter(|e| e.kind != "register")
            .collect::<Vec<_>>()
    });
    let omitted = events
        .as_ref()
        .map_or(0, |rows| rows.len().saturating_sub(24));
    let events = events.as_ref().map(|rows| &rows[..rows.len().min(24)]);
    let ok = result.ok && loaded == Some(included) && action.is_some();
    let summary = if ok {
        format!(
            "Simulated {side} {kind} {name} · {} files · observed only",
            included.len()
        )
    } else {
        format!(
            "Could not simulate {kind} {name} · {}",
            result.error.as_deref().unwrap_or("partial load")
        )
    };
    Ok((json!({"executed":ok,"source":plan.revision,"revision":digest.finalize().iter().map(|b|format!("{b:02x}")).collect::<String>(),"side":side,
        "staged":staged,"kind":kind,"name":name,"loaded":loaded,"observations":events,"omitted":omitted,"error":result.error,
        "assertions":0,"live":false}).to_string(),ok,summary))
}

pub fn handle(
    req: &AgentTurnRequest,
    services: &HarnessServices,
    args: &Value,
) -> (String, bool, String) {
    check(req, services, args).unwrap_or_else(tool_err)
}
