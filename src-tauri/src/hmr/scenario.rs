//! One isolated Lua state per side. Assertions are data, never code evaluated in the guest.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::hmr::simulator::{run_scenario, SimResult};
    fn run(code: &str, action: Json) -> SimResult {
        let task: Scenario = serde_json::from_value(json!({"side":"server","scripts":[
            {"path":"settings.lua","code":"local secret = 8\nShop = { tea = 7 }"},
            {"path":"counter.lua","code":code}
        ],"actions":[action]}))
        .unwrap();
        run_scenario("counter", task, None)
    }
    #[test]
    fn a_command_must_run_and_produce_the_right_output() {
        let action =
            json!({"kind":"command","name":"tea","expect":[{"kind":"print","args":["7"]}]});
        let code = "RegisterCommand('tea',function() assert(not secret) print(Shop.tea) end,false)";
        let res = run(code, action.clone());
        assert!(res.ok, "{:?}", res.error);
        let report = res.evidence.unwrap();
        assert_eq!(report.loaded, ["settings.lua", "counter.lua"]);
        assert!(report.checks[0].passed);
        let offset = report.action_start.unwrap();
        assert_eq!(offset, 1);
        assert_eq!(report.observations[offset].kind, "print");
        assert!(!run(&code.replace("'tea'", "'coffee'"), action.clone()).ok);
        assert!(
            !run(
                "print(7) RegisterCommand('tea',function() end,false)",
                action.clone()
            )
            .evidence
            .unwrap()
            .checks[0]
                .passed
        );
        assert!(
            !run(&code.replace("Shop.tea", "2"), action)
                .evidence
                .unwrap()
                .checks[0]
                .passed
        );
    }
    #[test]
    fn client_focus_and_input_persist_through_actions_but_not_across_runs() {
        let code = r#"
            assert(not IsNuiFocused() and not IsNuiFocusKeepingInput())
            RegisterCommand('open',function()
                SetNuiFocus(true,true)
                SetNuiFocusKeepInput(true)
            end,false)
            RegisterNUICallback('close',function(_,reply)
                assert(IsNuiFocused() and IsNuiFocusKeepingInput())
                SetNuiFocus(false,false)
                SetNuiFocusKeepInput(false)
                reply({focused=IsNuiFocused(), input=IsNuiFocusKeepingInput()})
            end)
        "#;
        let task: Scenario = serde_json::from_value(json!({"side":"client",
            "scripts":[{"path":"client.lua","code":code}],
            "actions":[
                {"kind":"command","name":"open","expect":[
                    {"kind":"call","name":"SetNuiFocus","args":[true,true]},
                    {"kind":"call","name":"SetNuiFocusKeepInput","args":[true]}
                ]},
                {"kind":"nui","name":"close","expect":[
                    {"kind":"call","name":"SetNuiFocus","args":[false,false]},
                    {"kind":"call","name":"SetNuiFocusKeepInput","args":[false]},
                    {"kind":"reply","name":"close","args":[{"focused":false,"input":false}]}
                ]},
                {"kind":"command","name":"open","expect":[{"kind":"call","name":"SetNuiFocus","args":[true,true]}]}
            ]
        })).unwrap();
        for _ in 0..2 {
            let output = run_scenario("counter", task.clone(), None);
            assert!(output.ok, "{:?}", output.error);
            let checks = output.evidence.unwrap().checks;
            assert_eq!(checks.len(),6);
            assert!(checks.iter().all(|check| check.passed));
        }
        let invalid=run("SetNuiFocusKeepInput(true)",json!({"kind":"startup","expect":[]}));
        assert!(!invalid.ok);
        assert!(invalid.error.unwrap().contains("SetNuiFocusKeepInput"));
    }

    #[test]
    fn captures_target_quantity_and_side_effects() {
        let code="RegisterNetEvent('order') AddEventHandler('order',function(n) Shop.sold=n TriggerClientEvent('result',source,{qty=n,price=Shop.tea}) end)";
        let action = json!({"kind":"event","name":"order","args":[2],"expect":[{"kind":"client","name":"result","args":[1,{"price":7,"qty":2}]},{"kind":"state","name":"Shop.sold","args":[2]}]});
        assert!(run(code, action.clone())
            .evidence
            .unwrap()
            .checks
            .iter()
            .all(|c| c.passed));
        assert!(
            !run(&code.replace("price=Shop.tea", "price=0"), action)
                .evidence
                .unwrap()
                .checks[0]
                .passed
        );
    }
    #[test]
    fn distinguishes_vorp_transfers_from_a_log_message() {
        let code = "local api=exports.vorp_core:GetCore()
            RegisterNetEvent('reward', function(n)
                api.getUser(source).getUsedCharacter.addCurrency(0,Shop.tea*n)
                exports.vorp_inventory:addItem(source,'tea',n)
            end)";
        let action = json!({"kind":"event","name":"reward","args":[3],"expect":[
            {"kind":"money","name":"addCurrency","args":[0,21]},
            {"kind":"inventory","name":"addItem","args":[1,"tea",3]}
        ]});
        let real = run(code, action.clone());
        assert!(real.ok, "{:?}", real.error);
        assert!(real.evidence.unwrap().checks.iter().all(|c| c.passed));
        let printed = run(
            "RegisterNetEvent('reward',function() print('[VORP] addCurrency(0, 21.00)') end)",
            action,
        );
        assert!(printed.evidence.unwrap().checks.iter().all(|c| !c.passed));
    }
    #[test]
    fn nui_replies_are_once_and_duplicates_fail() {
        let code = "RegisterNUICallback('tap',function(data,cb) cb({id=data.id}) end)";
        let action = json!({"kind":"nui","name":"tap","args":[{"id":"jam"}],"expect":[{"kind":"reply","name":"tap","args":[{"id":"jam"}]}]});
        assert!(run(code, action.clone()).evidence.unwrap().checks[0].passed);
        assert!(!run(&code.repeat(2), action.clone()).ok);
        assert!(
            !run(&code.replace(" end)", " cb({}) end)"), action)
                .evidence
                .unwrap()
                .checks[0]
                .passed
        );
    }
    #[test]
    fn selected_prompt_control_mode_and_lifetime_are_checked() {
        let code = r#"
          local h=UiPromptRegisterBegin()
          local other=UiPromptRegisterBegin()
          UiPromptSetControlAction(h,0xCEFD9220)
          UiPromptSetControlAction(other,77)
          UiPromptSetStandardMode(h,true)
          UiPromptSetStandardMode(other,true)
          assert(not UiPromptHasStandardModeCompleted(h,0))
          UiPromptRegisterEnd(h)
          UiPromptRegisterEnd(other)
          assert(UiPromptHasStandardModeCompleted(h,0))
          assert(not UiPromptHasStandardModeCompleted(other,0))
          assert(not UiPromptHasHoldModeCompleted(h))
          assert(not IsControlJustPressed(0,77))
          UiPromptSetVisible(h,false)
          assert(not UiPromptHasStandardModeCompleted(h,0))
          UiPromptSetVisible(h,true)
          UiPromptSetEnabled(h,0)
          assert(not UiPromptHasStandardModeCompleted(h,0))
          UiPromptDelete(h)
          assert(not UiPromptHasStandardModeCompleted(h,0))
        "#;
        let task: Scenario = serde_json::from_value(json!({
            "side":"client", "completed":"tap", "control":0xCEFD9220u32,
            "scripts":[{"path":"keys.lua","code":code}]
        }))
        .unwrap();
        let res = run_scenario("a", task, None);
        assert!(res.ok, "{:?}", res.error);
    }

    #[test]
    fn dispatch_local_follows_only_local_events_and_bounds_cycles() {
        let mut task: Scenario = serde_json::from_value(json!({
            "side":"client","dispatch_local":true,
            "scripts":[{"path":"signals.lua","code":"
                AddEventHandler('one',function(i) TriggerEvent('two',i+1) end)
                AddEventHandler('two',function(i) TriggerServerEvent('two',i) end)"}],
            "actions":[{"kind":"event","name":"one","args":[40],"expect":[
                {"kind":"server","name":"two","args":[41]}
            ]}]
        }))
        .unwrap();
        let result = run_scenario("a", task.clone(), None);
        assert!(result.ok, "{:?}", result.error);
        assert!(result.evidence.unwrap().checks[0].passed);
        task.dispatch_local = false;
        assert!(
            !run_scenario("a", task.clone(), None)
                .evidence
                .unwrap()
                .checks[0]
                .passed
        );
        task.dispatch_local = true;
        task.scripts[0].code = task.scripts[0]
            .code
            .replace("TriggerServerEvent", "TriggerEvent");
        assert!(run_scenario("a", task, None)
            .error
            .unwrap()
            .contains("Local event loop"));
    }

    #[test]
    fn isolates_game_sides_and_reports_the_file_that_failed_to_load() {
        let task:Scenario=serde_json::from_value(json!({"side":"client","scripts":[{"path":"client.lua","code":"assert(not IsDuplicityVersion())"},{"path":"menu.lua","code":"error('stop')"}]})).unwrap();
        let res = run_scenario("a", task, None);
        assert!(res.error.unwrap().contains("menu.lua"));
        assert_eq!(res.evidence.unwrap().loaded, ["client.lua"]);
    }
}

use super::simulator::{charge_sim_output, preprocess_cfx_backticks};
use mlua::{ChunkMode, Error, Function, Lua, LuaSerdeExt, MultiValue, Result, Value};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone, Deserialize)]
pub struct Script {
    pub path: String,
    pub code: String,
}
#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Scenario {
    pub side: String,
    pub scripts: Vec<Script>,
    pub actions: Vec<Action>,
    pub player: Option<u32>,
    pub coords: Option<[f64; 3]>,
    pub completed: Option<String>,
    /// Selecting an input enables per-handle prompt registration and key matching.
    pub control: Option<u32>,
    /// Opt into synchronous local callbacks for connected client scenarios.
    pub dispatch_local: bool,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub args: Vec<Json>,
    pub expect: Vec<Expectation>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expectation {
    pub kind: String,
    #[serde(default)]
    pub name: String,
    pub args: Option<Vec<Json>>,
    pub contains: Option<String>,
    pub count: Option<usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Evidence {
    pub side: String,
    pub loaded: Vec<String>,
    pub observations: Vec<Observation>,
    /// Index of the first observation produced by the first requested action.
    /// Startup output is still available to the inspector but is not an action result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_start: Option<usize>,
    pub checks: Vec<Check>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub kind: String,
    pub name: String,
    pub args: Vec<Json>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Check {
    pub action: String,
    pub expected: String,
    pub observed: String,
    pub passed: bool,
}

fn fail(why: impl Into<String>) -> Error {
    Error::RuntimeError(why.into())
}

// Never ask a script to serialize itself. Bound nesting, fan-out, bytes and total reports.
pub(super) fn snapshot(v: Value, depth: usize, left: &mut usize) -> Result<Json> {
    if depth > 8 || *left == 0 {
        return Err(fail("Event payload too large or cyclic"));
    }
    *left -= 1;
    charge_sim_output(32)?;
    Ok(match v {
        Value::Boolean(b) => json!(b),
        Value::Integer(n) => json!(n),
        Value::Number(n) => json!(n),
        Value::String(s) => {
            charge_sim_output(s.as_bytes().len())?;
            json!(s.to_string_lossy())
        }
        Value::Table(t) => {
            let mut obj = serde_json::Map::new();
            let mut array = true;
            for pair in t.pairs::<Value, Value>() {
                let (k, val) = pair?;
                let key = match k {
                    Value::String(s) => {
                        array = false;
                        charge_sim_output(s.as_bytes().len())?;
                        s.to_string_lossy()
                    }
                    Value::Integer(n) => n.to_string(),
                    _ => return Err(fail("Unsupported event field type")),
                };
                obj.insert(key, snapshot(val, depth + 1, left)?);
            }
            if array && !obj.is_empty() && (1..=obj.len()).all(|i| obj.contains_key(&i.to_string()))
            {
                Json::Array(
                    (1..=obj.len())
                        .map(|i| obj.remove(&i.to_string()).unwrap())
                        .collect(),
                )
            } else {
                Json::Object(obj)
            }
        }
        Value::Nil => Json::Null,
        _ => json!("<unsupported>"),
    })
}
fn matches(want: &Json, actual: &Json) -> bool {
    match (want, actual) {
        (Json::Object(a), Json::Object(b)) => a
            .iter()
            .all(|(key, v)| b.get(key).is_some_and(|x| matches(v, x))),
        (Json::Array(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, x)| matches(v, x))
        }
        (Json::Number(a), Json::Number(b)) => {
            a == b || (a.is_f64() || b.is_f64()) && a.as_f64() == b.as_f64()
        }
        _ => want == actual,
    }
}
fn concise(s: String) -> String {
    s.chars().take(600).collect()
}

pub fn execute(lua: &Lua, task: &Scenario, evidence: &mut Evidence) -> Result<()> {
    if !matches!(task.side.as_str(), "client" | "server" | "shared")
        || task.scripts.is_empty()
        || task.scripts.len() > 256
        || task.scripts.iter().map(|s| s.code.len()).sum::<usize>() > 4 * 1024 * 1024
        || task.actions.len() > 64
    {
        return Err(fail(
            "Choose a client or server, up to 256 files (4 MB) and up to 64 actions.",
        ));
    }
    evidence.side = task.side.clone();
    let observations = Rc::new(RefCell::new(Vec::new()));
    let out = observations.clone();
    let record =
        lua.create_function(move |_, (kind, name, args): (String, String, MultiValue)| {
            charge_sim_output(kind.len() + name.len())?;
            let mut left = 512;
            let args = args
                .into_iter()
                .map(|v| snapshot(v, 0, &mut left))
                .collect::<Result<_>>()?;
            out.borrow_mut().push(Observation { kind, name, args });
            Ok(())
        })?;
    let run: Function = lua
        .load(include_str!("scenario.lua"))
        .set_name("Scout actions")
        .call((
            record,
            task.side.clone(),
            task.player.unwrap_or(1),
            task.coords.map(|c| lua.to_value(&c)).transpose()?,
            task.completed.clone(),
            task.control,
            task.dispatch_local,
        ))?;
    let result = (|| {
        for script in &task.scripts {
            lua.load(preprocess_cfx_backticks(&script.code))
                .set_name(&script.path)
                .set_mode(ChunkMode::Text)
                .exec()?;
            evidence.loaded.push(script.path.clone());
        }
        for (i, action) in task.actions.iter().enumerate() {
            if !matches!(
                action.kind.as_str(),
                "command" | "nui" | "event" | "startup"
            ) || (action.kind == "startup" && i != 0)
                || action.expect.len() > 32
                || action.args.len() > 64
            {
                return Err(fail(
                    "Use a command, event, NUI or initial startup action with up to 32 assertions.",
                ));
            }
            let fields: Vec<_> = action
                .expect
                .iter()
                .filter(|x| x.kind == "state")
                .map(|x| x.name.clone())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let start = if action.kind == "startup" {
                0
            } else {
                observations.borrow().len()
            };
            evidence.action_start.get_or_insert(start);
            run.call::<()>((
                action.kind.as_str(),
                action.name.as_str(),
                lua.to_value(&action.args)?,
                lua.to_value(&fields)?,
            ))?;
            for e in &action.expect {
                let entries = observations.borrow();
                let same: Vec<_> = entries[start..]
                    .iter()
                    .filter(|x| x.kind == e.kind && x.name == e.name)
                    .collect();
                let n = same
                    .iter()
                    .filter(|x| {
                        e.args.as_ref().is_none_or(|a| {
                            a.len() == x.args.len()
                                && a.iter().zip(&x.args).all(|(v, actual)| matches(v, actual))
                        }) && e.contains.as_ref().is_none_or(|t| {
                            x.args
                                .iter()
                                .any(|v| v.as_str().is_some_and(|s| s.contains(t)))
                        })
                    })
                    .count();
                let expected = e.count.unwrap_or(1);
                evidence.checks.push(Check {
                    action: format!("{} {}", action.kind, action.name).trim().into(),
                    expected: concise(format!(
                        "{} {} {} × {expected}",
                        e.kind,
                        e.name,
                        e.args
                            .as_ref()
                            .map(|a| json!(a).to_string())
                            .or_else(|| e.contains.clone())
                            .unwrap_or_default()
                    )),
                    observed: concise(format!(
                        "{n} matched, {} total {}",
                        same.len(),
                        serde_json::to_string(
                            &same.iter().take(4).map(|x| &x.args).collect::<Vec<_>>()
                        )
                        .unwrap_or_default()
                    )),
                    passed: n == expected
                        && (expected == 0 || e.contains.is_some() || same.len() == expected),
                });
            }
        }
        Ok(())
    })();
    evidence.observations = observations.take();
    result
}
