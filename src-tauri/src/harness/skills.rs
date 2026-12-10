use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoutSkill {
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub source: String, // "builtin" | "workspace"
    pub path: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub source: String,
    pub path: Option<String>,
}

/// Discover all active skills: 8 bundled RedM expert skills + workspace `.scout/skills/*/SKILL.md`
pub fn discover_skills(workspace_root: Option<&str>) -> Vec<ScoutSkill> {
    let mut skills = builtin_redm_skills();

    if let Some(ws) = workspace_root {
        let root = Path::new(ws);
        for rel in [".scout/skills", ".agents/skills"] {
            let dir = root.join(rel);
            if let Ok(rd) = fs::read_dir(&dir) {
                for ent in rd.filter_map(|e| e.ok()) {
                    let skill_md = ent.path().join("SKILL.md");
                    if skill_md.is_file() {
                        if let Ok(raw) = fs::read_to_string(&skill_md) {
                            let fallback_name = ent
                                .file_name()
                                .to_string_lossy()
                                .to_string();
                            let parsed = parse_skill_md(&fallback_name, &skill_md, &raw);
                            // Workspace skill overrides builtin with same name
                            skills.retain(|s| s.name != parsed.name);
                            skills.push(parsed);
                        }
                    }
                }
            }
        }
    }

    skills
}

pub fn list_skill_summaries(workspace_root: Option<&str>) -> Vec<SkillSummary> {
    discover_skills(workspace_root)
        .into_iter()
        .map(|s| SkillSummary {
            name: s.name,
            description: s.description,
            triggers: s.triggers,
            source: s.source,
            path: s.path,
        })
        .collect()
}

pub fn load_skill_by_name(workspace_root: Option<&str>, name: &str) -> Option<ScoutSkill> {
    let needle = name.trim().to_ascii_lowercase();
    discover_skills(workspace_root)
        .into_iter()
        .find(|s| s.name.to_ascii_lowercase() == needle)
}

/// Progressive disclosure: compact frontmatter-only index (~30 tokens/skill) injected into system prompt
pub fn build_skills_prompt_index(workspace_root: Option<&str>, enabled_filter: Option<&[String]>) -> String {
    let skills = discover_skills(workspace_root);
    let mut out = String::from(
        "## Available Procedural Skills (Progressive Disclosure — call `load_skill` when relevant)\n",
    );
    for s in skills {
        if let Some(allowed) = enabled_filter {
            if !allowed.is_empty() && !allowed.iter().any(|a| a == &s.name) {
                continue;
            }
        }
        out.push_str(&format!("- `{}` ({}): {}\n", s.name, s.source, s.description));
    }
    out
}

/// Create a custom workspace `SKILL.md` in `<workspace>/.scout/skills/<slug>/SKILL.md`
pub fn create_workspace_skill(
    workspace_root: &Path,
    name: &str,
    description: &str,
    body: &str,
) -> anyhow::Result<String> {
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let folder = workspace_root.join(".scout").join("skills").join(&slug);
    fs::create_dir_all(&folder)?;
    let path = folder.join("SKILL.md");
    let content = format!(
        "---\nname: {}\ndescription: {}\n---\n\n{}\n",
        slug,
        description.trim(),
        body.trim()
    );
    fs::write(&path, content)?;
    Ok(path.to_string_lossy().to_string())
}

fn parse_skill_md(fallback_name: &str, path: &std::path::Path, raw: &str) -> ScoutSkill {
    let mut name = fallback_name.to_string();
    let mut description = String::from("Workspace custom skill.");
    let mut triggers = Vec::new();
    let mut body = raw.to_string();

    if let Some(rest) = raw.strip_prefix("---") {
        if let Some(end_idx) = rest.find("\n---") {
            let fm = &rest[..end_idx];
            body = rest[end_idx + 4..].trim().to_string();
            for line in fm.lines() {
                if let Some(v) = line.strip_prefix("name:") {
                    name = v.trim().trim_matches('"').trim_matches('\'').to_string();
                } else if let Some(v) = line.strip_prefix("description:") {
                    description = v.trim().trim_matches('"').trim_matches('\'').to_string();
                } else if let Some(v) = line.strip_prefix("triggers:") {
                    triggers = v
                        .trim()
                        .trim_matches('[')
                        .trim_matches(']')
                        .split(',')
                        .map(|t| t.trim().trim_matches('"').trim_matches('\'').to_string())
                        .filter(|t| !t.is_empty())
                        .collect();
                }
            }
        }
    }

    ScoutSkill {
        name,
        description,
        triggers,
        source: "workspace".into(),
        path: Some(path.to_string_lossy().to_string()),
        body,
    }
}

fn builtin_redm_skills() -> Vec<ScoutSkill> {
    vec![
        ScoutSkill {
            name: "feather-framework".into(),
            description: "Feather Core & Feather Menu conventions: initiate exports, { ok, value } contracts, UI pages, and character APIs.".into(),
            triggers: vec!["feather".into(), "feather-core".into(), "feather-menu".into()],
            source: "builtin".into(),
            path: None,
            body: r#"# Feather Framework Expert Skill
1. Initialize via modern exports:
   - `local FeatherCore = exports['feather-core'].initiate()`
   - `local FeatherMenu = exports['feather-menu'].initiate()`
2. Use structured `{ ok = true, value = ... }` / `{ ok = false, error = '...' }` return contracts for modular services.
3. For `feather-menu`:
   - Register a menu once with `FeatherMenu:RegisterMenu('res:menu_id', { top = '40%', left = '20px', draggable = true })`.
   - Build pages via `local Page = Menu:RegisterPage('main')` and `Page:RegisterElement('header' | 'button' | 'input' | 'slider' | 'line', opts, callback)`.
   - Close menus cleanly in `onResourceStop` via `Menu:Close()` so NUI focus never sticks during HMR.
4. Keep `fxmanifest.lua` on `fx_version 'cerulean'`, `game 'rdr3'`, `rdr3_warning`, and `lua54 'yes'`."#.into(),
        },
        ScoutSkill {
            name: "vorp-core".into(),
            description: "VORP Core & vorp_inventory modern Lua 5.4 patterns: exports.vorp_core:GetCore(), character currency, inventory, and server callbacks.".into(),
            triggers: vec!["vorp".into(), "vorp_core".into(), "vorp_inventory".into()],
            source: "builtin".into(),
            path: None,
            body: r#"# VORP Core Modern Skill
1. ALWAYS use modern export initialization — NEVER legacy `TriggerEvent('getCore', ...)`:
   - `local VORPcore = exports.vorp_core:GetCore()`
2. Server-side character lookup:
   ```lua
   local User = VORPcore.getUser(src)
   if not User then return end
   local Character = User.getUsedCharacter
   -- Currency: 0 = cash, 1 = gold, 2 = rol
   if Character.money < total then return end
   Character.removeCurrency(0, total)
   ```
3. Inventory via `exports.vorp_inventory`:
   - `exports.vorp_inventory:canCarryItem(src, item, qty)` before `addItem(src, item, qty, metadata)`
   - `exports.vorp_inventory:getItemCount(src, nil, item)` and `subItem(src, item, qty)`
4. Use `VORPcore.Callback.Register` / `VORPcore.Callback.TriggerAwait` for client↔server RPCs."#.into(),
        },
        ScoutSkill {
            name: "bcc-scripts".into(),
            description: "BCC Scripts & bcc-utils conventions: Prompts, Blips, Peds, RPCs, Discord webhooks, and FeatherMenu integration.".into(),
            triggers: vec!["bcc".into(), "bcc-utils".into()],
            source: "builtin".into(),
            path: None,
            body: r#"# BCC Scripts & bcc-utils Skill
1. Initialize via `local BccUtils = exports['bcc-utils'].initiate()`.
2. Prompts:
   ```lua
   local PromptGroup = BccUtils.Prompts:SetupPromptGroup()
   local prompt = PromptGroup:RegisterPrompt('Open Shop', 0x760A9C6F, 1, 1, true, 'hold', { timedeventhash = 'MEDIUM_TIMED_EVENT' })
   ```
   Call `PromptGroup:ShowGroup('Shop')` inside an adaptive proximity loop and check `if prompt:HasCompleted() then ... end`.
3. Blips & Peds via `BccUtils.Blips:SetBlip(...)` and `BccUtils.Ped:Create(...)`; track every handle and call `:Remove()` in `onResourceStop`.
4. Use `BccUtils.RPC:Register('res:rpcName', function(params, cb, src) ... end)` and `BccUtils.RPC:CallAsync('res:rpcName', payload)` for typed RPCs."#.into(),
        },
        ScoutSkill {
            name: "rsg-redem".into(),
            description: "RSG-Core, RedEM:RP 2023 Reboot, and jo_libs cross-framework bridge conventions.".into(),
            triggers: vec!["rsg".into(), "redem".into(), "jo_libs".into()],
            source: "builtin".into(),
            path: None,
            body: r#"# RSG-Core, RedEM:RP 2023 & jo_libs Skill
1. RSG-Core: `local RSGCore = exports['rsg-core']:GetCoreObject()`; server player via `RSGCore.Functions.GetPlayer(src)`, money via `Player.Functions.RemoveMoney('cash', amount, 'reason')`.
2. RedEM:RP 2023: `local RedEM = exports['redem_roleplay']:RedEM()`; server player via `RedEM.GetPlayer(src)`.
3. Cross-framework scripts with `jo_libs`:
   - Add `'@jo_libs/init.lua'` to `shared_scripts` and `jo_libs { 'framework-bridge', 'notification', 'prompt' }` in `fxmanifest.lua`.
   - Use `jo.framework:getUser(src)` so the same resource runs identically on Feather, VORP, RSG-Core, and RedEM:RP."#.into(),
        },
        ScoutSkill {
            name: "rdr3-dataview-natives".into(),
            description: "RDR3 low-level native mastery: 64-bit hashes, DataView 8-byte struct packing, Citizen.ResultAs*, invisible ped fix, UiPrompts & UiFeed.".into(),
            triggers: vec!["dataview".into(), "invokenative".into(), "uiprompt".into(), "uifeed".into(), "ped".into()],
            source: "builtin".into(),
            path: None,
            body: r#"# RDR3 Natives, DataView & Hidden Gotchas Skill
1. NEVER invent a 64-bit `0x...` hash — ALWAYS verify with `redlookup_search` or `redlookup_verify_hash`.
2. Invisible Ped Fix: Every `CreatePed` in RedM MUST call `Citizen.InvokeNative(0x283978A15512B2FE, ped, true)` (`_SET_RANDOM_OUTFIT_VARIATION`) or the ped renders invisible!
3. Return type sentinels for raw `Citizen.InvokeNative(hash, ...)`:
   - Pass `Citizen.ResultAsString()`, `Citizen.ResultAsInteger()`, `Citizen.ResultAsFloat()`, or `Citizen.ResultAsVector()` as the FINAL argument.
4. DataView 8-byte alignment: RDR3 struct fields are 8-byte aligned (stride 8, even for int32/bool/float!). Use `DataView.ArrayBuffer(8 * count)` and read/write at offsets `0, 8, 16, 24...`.
5. Compile-time backticks: Use `` `a_c_horse_arabian_white` `` instead of `GetHashKey('a_c_horse_arabian_white')`."#.into(),
        },
        ScoutSkill {
            name: "redm-nui-studio".into(),
            description: "Production RedM NUI frontend/Lua bridge: GetParentResourceName(), RegisterNUICallback, SendNUIMessage, Esc close, and focus safety.".into(),
            triggers: vec!["nui".into(), "ui_page".into(), "html".into(), "vue".into(), "react".into()],
            source: "builtin".into(),
            path: None,
            body: r#"# RedM NUI Studio Skill
1. Lua → NUI: `SendNUIMessage({ action = 'open', payload = data })` + `SetNuiFocus(true, true)`.
2. NUI → Lua:
   ```js
   const res = typeof GetParentResourceName === 'function' ? GetParentResourceName() : 'dev';
   const resp = await fetch(`https://${res}/close`, {
     method: 'POST',
     headers: { 'Content-Type': 'application/json' },
     body: JSON.stringify(payload),
   });
   ```
3. Lua callback MUST always invoke `cb({ ok = true })` so Chromium does not hang waiting on the fetch promise.
4. Bind `Escape` in JS to post `/close`, and ALWAYS call `SetNuiFocus(false, false)` inside `onResourceStop`."#.into(),
        },
        ScoutSkill {
            name: "redm-security-resmon-audit".into(),
            description: "Server-authoritative anti-exploit checks, parameterized oxmysql anti-SQLi, and 0.00ms idle client resmon patterns.".into(),
            triggers: vec!["audit".into(), "security".into(), "resmon".into(), "oxmysql".into(), "sql".into()],
            source: "builtin".into(),
            path: None,
            body: r#"# RedM Security & 0.00ms Resmon Audit Skill
1. Server Authority: Never trust client-supplied prices, item names, rewards, or target coordinates. Validate catalog lookup, quantity bounds (`math.floor`), player distance, and per-player cooldowns on the server.
2. SQL Injection Prevention: NEVER concatenate user/client values into SQL strings (`..`). ALWAYS use `MySQL.prepare.await('SELECT ... WHERE id = ?', { id })` or `MySQL.query.await(..., { ... })`.
3. 0.00ms Idle Resmon: Eliminate unconditional `Wait(0)` loops! Use adaptive sleep (`local sleep = 1000`, drop to `250` within 15m, `0` only within 3m when drawing prompts/markers).
4. State Bags: Avoid spamming `Entity(e).state:set(..., true)` inside tight ticks; debounce or trigger only on state transitions."#.into(),
        },
        ScoutSkill {
            name: "redm-zero-relog-hmr".into(),
            description: "Zero-relog RedM HMR engineering: complete onResourceStop entity/prompt/blip/NUI cleanup so Live Reload restarts scripts cleanly, plus the scout-hmr:resourceRestarted hook.".into(),
            triggers: vec!["hmr".into(), "reload".into(), "onResourceStop".into(), "cleanup".into()],
            source: "builtin".into(),
            path: None,
            body: r#"# RedM Zero-Relog HMR Skill
1. Track every client runtime handle in module-local arrays: `prompts`, `blips`, `peds`, `objects`, `cameras`.
2. Register `AddEventHandler('onResourceStop', function(res) ... end)`:
   - Guard with `if res ~= GetCurrentResourceName() then return end`.
   - Call `SetNuiFocus(false, false)`, delete prompts (`UiPromptDelete`), remove blips (`RemoveBlip`), delete spawned entities (`DeleteEntity`), and clear ped tasks/cameras.
3. Keep tunable values in `config.lua` with a global `Config = Config or {}` table. Saving any file restarts the script through Live Reload, so all state must be rebuilt on start.
4. Live Reload does not replay framework "character loaded" events. To set up again for players who are already in game, listen for `AddEventHandler('scout-hmr:resourceRestarted', function(name) if name == GetCurrentResourceName() then ... end end)` on the client and server."#.into(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_builtin_redm_skills_and_index() {
        let list = list_skill_summaries(None);
        assert_eq!(list.len(), 8);
        let idx = build_skills_prompt_index(None, None);
        assert!(idx.contains("feather-framework"));
        assert!(idx.contains("rdr3-dataview-natives"));

        let loaded = load_skill_by_name(None, "rdr3-dataview-natives").unwrap();
        assert!(loaded.body.contains("0x283978A15512B2FE"));
    }
}
