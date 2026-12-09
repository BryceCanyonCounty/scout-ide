use crate::redlookup::{normalize_hex, RedLookupEngine};
use mlua::{Function, Lua, MultiValue, Result as LuaResult, Table, Value};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimLog {
    pub level: String, // "print" | "event" | "native" | "sql" | "framework" | "warn" | "error"
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimNativeCall {
    pub hash: String,
    pub resolved_name: Option<String>,
    pub verified: bool,
    pub args: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimEventCall {
    pub direction: String, // "local" | "server" | "client" | "register" | "rpc"
    pub name: String,
    pub args: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimTimelineEvent {
    pub at_us: u64,
    pub kind: String, // "thread" | "wait" | "native" | "event" | "sql" | "nui" | "print"
    pub label: String,
    pub detail: String,
    pub duration_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimResmonProfile {
    pub estimated_ms: f64,
    pub rating: String, // "excellent" | "good" | "heavy" | "critical"
    pub thread_count: usize,
    pub wait_zero_ticks: usize,
    pub min_wait_ms: i64,
    pub avg_wait_ms: f64,
    pub native_calls: usize,
    pub event_calls: usize,
    pub sql_calls: usize,
    pub advice: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimResult {
    pub ok: bool,
    pub duration_ms: u64,
    pub logs: Vec<SimLog>,
    pub events: Vec<SimEventCall>,
    pub natives: Vec<SimNativeCall>,
    pub sql_queries: Vec<String>,
    pub timeline: Vec<SimTimelineEvent>,
    pub resmon: SimResmonProfile,
    pub error: Option<String>,
}

/// Real Jenkins one-at-a-time 32-bit hash (matches RAGE / Cfx.re `joaat` and backtick hashes)
pub fn joaat(input: &str) -> u32 {
    let mut hash: u32 = 0;
    for b in input.to_ascii_lowercase().bytes() {
        hash = hash.wrapping_add(b as u32);
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash = hash.wrapping_add(hash << 15);
    hash
}

/// Convert Cfx.re compile-time backtick literals (`` `a_c_horse_arabian_white` ``) into `joaat("...")`
/// so standard Lua 5.4 executes RedM LuaGLM scripts seamlessly.
fn preprocess_cfx_backticks(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 64);
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut in_comment = false;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if in_comment {
            out.push(ch);
            if ch == '\n' {
                in_comment = false;
            }
            i += 1;
            continue;
        }
        if !in_single && !in_double && ch == '-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            in_comment = true;
            out.push_str("--");
            i += 2;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '`' && !in_single && !in_double {
            if let Some(rel_end) = src[i + 1..].find('`') {
                let lit = &src[i + 1..i + 1 + rel_end];
                if !lit.contains('\n') {
                    out.push_str(&format!("joaat({:?})", lit));
                    i = i + 2 + rel_end;
                    continue;
                }
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// Parse-only Lua 5.4 syntax verification (zero execution, <1ms) returning `(1-based line, message)` on syntax error.
pub fn check_lua_syntax(file_name: &str, source: &str) -> Option<(usize, String)> {
    let lua = Lua::new();
    let preprocessed = preprocess_cfx_backticks(source);
    match lua.load(&preprocessed).set_name(file_name).into_function() {
        Ok(_) => None,
        Err(err) => {
            let msg = err.to_string();
            let line = extract_lua_error_line(&msg).unwrap_or(1);
            Some((line, clean_lua_error_msg(&msg)))
        }
    }
}

fn extract_lua_error_line(msg: &str) -> Option<usize> {
    // mlua formats syntax errors like `syntax error: [string "..."]:14: unexpected symbol near ...`
    for part in msg.split(':') {
        let t = part.trim();
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = t.parse::<usize>() {
                if n > 0 {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn clean_lua_error_msg(msg: &str) -> String {
    if let Some(idx) = msg.rfind("]:") {
        let tail = &msg[idx + 2..];
        if let Some(colon) = tail.find(':') {
            return tail[colon + 1..].trim().to_string();
        }
    }
    msg.trim().to_string()
}

/// Execute a RedM Lua 5.4 script inside Scout's headless Cfx/Framework mock VM in <15ms.
pub fn run_headless_lua(
    resource_name: &str,
    file_name: &str,
    source: &str,
    redlookup: Option<&Arc<RedLookupEngine>>,
) -> SimResult {
    let started = Instant::now();
    let logs = Arc::new(Mutex::new(Vec::<SimLog>::new()));
    let events = Arc::new(Mutex::new(Vec::<SimEventCall>::new()));
    let natives = Arc::new(Mutex::new(Vec::<SimNativeCall>::new()));
    let sql_queries = Arc::new(Mutex::new(Vec::<String>::new()));
    let timeline = Arc::new(Mutex::new(Vec::<SimTimelineEvent>::new()));
    let wait_samples = Arc::new(Mutex::new(Vec::<i64>::new()));
    let thread_count = Arc::new(Mutex::new(0usize));

    let lua = Lua::new();
    let res_name_owned = resource_name.to_string();

    let setup_result: LuaResult<()> = (|| {
        let g = lua.globals();

        // 1. Capture print()
        {
            let logs_c = logs.clone();
            g.set(
                "print",
                lua.create_function(move |_, args: MultiValue| {
                    let line = args
                        .iter()
                        .map(format_lua_val)
                        .collect::<Vec<_>>()
                        .join("\t");
                    logs_c.lock().unwrap().push(SimLog {
                        level: "print".into(),
                        message: line,
                    });
                    Ok(())
                })?,
            )?;
        }

        // 2. joaat & GetHashKey
        g.set(
            "joaat",
            lua.create_function(|_, s: String| Ok(joaat(&s) as i32))?,
        )?;
        g.set(
            "GetHashKey",
            lua.create_function(|_, s: String| Ok(joaat(&s) as i32))?,
        )?;

        // 3. GetCurrentResourceName & source
        g.set(
            "GetCurrentResourceName",
            lua.create_function(move |_, ()| Ok(res_name_owned.clone()))?,
        )?;
        g.set("source", 1)?;

        // 4. LuaGLM vector2 / vector3 / vector4 + distance `#(a - b)` operator support
        lua.load(
            r#"
            local vec_mt = {}
            vec_mt.__index = vec_mt
            function vec_mt.__sub(a, b)
                return setmetatable({ x = (a.x or 0) - (b.x or 0), y = (a.y or 0) - (b.y or 0), z = (a.z or 0) - (b.z or 0) }, vec_mt)
            end
            function vec_mt.__add(a, b)
                return setmetatable({ x = (a.x or 0) + (b.x or 0), y = (a.y or 0) + (b.y or 0), z = (a.z or 0) + (b.z or 0) }, vec_mt)
            end
            function vec_mt.__len(a)
                return math.sqrt((a.x or 0)^2 + (a.y or 0)^2 + (a.z or 0)^2)
            end
            function vec_mt.__tostring(a)
                return string.format("vector3(%.2f, %.2f, %.2f)", a.x or 0, a.y or 0, a.z or 0)
            end
            function vector2(x, y) return setmetatable({ x = x or 0, y = y or 0, z = 0 }, vec_mt) end
            function vector3(x, y, z) return setmetatable({ x = x or 0, y = y or 0, z = z or 0 }, vec_mt) end
            function vector4(x, y, z, w) return setmetatable({ x = x or 0, y = y or 0, z = z or 0, w = w or 0 }, vec_mt) end
            vec2, vec3, vec4 = vector2, vector3, vector4
            "#,
        )
        .exec()?;

        // 5. Thread & Wait simulator (caps infinite game loops cleanly after 2 ticks + records resmon/timeline!)
        let wait_ticks = Arc::new(Mutex::new(0usize));
        {
            let ticks_c = wait_ticks.clone();
            let waits_c = wait_samples.clone();
            let tl_w = timeline.clone();
            let wait_fn = lua.create_function(move |_, ms: Option<i64>| {
                let wait_ms = ms.unwrap_or(0);
                waits_c.lock().unwrap().push(wait_ms);
                tl_w.lock().unwrap().push(SimTimelineEvent {
                    at_us: started.elapsed().as_micros() as u64,
                    kind: "wait".into(),
                    label: format!("Wait({}ms)", wait_ms),
                    detail: if wait_ms == 0 {
                        "Every-frame tick yield (0ms)".into()
                    } else {
                        format!("Sleeps thread for {}ms", wait_ms)
                    },
                    duration_us: 12,
                });
                let mut t = ticks_c.lock().unwrap();
                *t += 1;
                if *t >= 2 {
                    return Err(mlua::Error::RuntimeError("__SCOUT_SIM_LOOP_STOP__".into()));
                }
                Ok(())
            })?;
            g.set("Wait", wait_fn.clone())?;

            let ticks_t = wait_ticks.clone();
            let logs_t = logs.clone();
            let tc_c = thread_count.clone();
            let tl_t = timeline.clone();
            let create_thread = lua.create_function(move |_, func: Function| {
                let tid = {
                    let mut c = tc_c.lock().unwrap();
                    *c += 1;
                    *c
                };
                let t0 = started.elapsed().as_micros() as u64;
                *ticks_t.lock().unwrap() = 0;
                let res = match func.call::<()>(()) {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        let s = e.to_string();
                        if s.contains("__SCOUT_SIM_LOOP_STOP__") {
                            logs_t.lock().unwrap().push(SimLog {
                                level: "info".into(),
                                message: format!("Thread #{} yielded cleanly after simulated tick cycle", tid),
                            });
                            Ok(())
                        } else {
                            Err(e)
                        }
                    }
                };
                let t1 = started.elapsed().as_micros() as u64;
                tl_t.lock().unwrap().push(SimTimelineEvent {
                    at_us: t0,
                    kind: "thread".into(),
                    label: format!("CreateThread #{}", tid),
                    detail: format!("Simulated in {}µs", t1.saturating_sub(t0)),
                    duration_us: t1.saturating_sub(t0).max(20),
                });
                res
            })?;
            g.set("CreateThread", create_thread.clone())?;

            // Citizen table + InvokeNative wired directly to RedLookup SQLite verification!
            let citizen = lua.create_table()?;
            citizen.set("Wait", wait_fn)?;
            citizen.set("CreateThread", create_thread)?;
            let natives_c = natives.clone();
            let logs_n = logs.clone();
            let tl_n = timeline.clone();
            let rl_opt = redlookup.cloned();
            citizen.set(
                "InvokeNative",
                lua.create_function(move |_, args: MultiValue| {
                    let t0 = started.elapsed().as_micros() as u64;
                    let mut iter = args.iter();
                    let hash_val = iter.next().map(format_lua_val).unwrap_or_default();
                    let norm_hash = if let Ok(num) = hash_val.parse::<u64>() {
                        format!("0x{:016X}", num)
                    } else if let Ok(num) = hash_val.parse::<i64>() {
                        format!("0x{:016X}", num as u64)
                    } else {
                        normalize_hex(&hash_val)
                    };
                    let rest: Vec<String> = iter.map(format_lua_val).collect();
                    let mut resolved_name = None;
                    let mut verified = false;
                    if let Some(ref rl) = rl_opt {
                        if let Ok(Some(entry)) = rl.lookup_exact(&norm_hash) {
                            resolved_name = Some(entry.camel_name.unwrap_or(entry.name));
                            verified = true;
                        }
                    }
                    let label = resolved_name.clone().unwrap_or_else(|| norm_hash.clone());
                    logs_n.lock().unwrap().push(SimLog {
                        level: if verified { "native".into() } else { "warn".into() },
                        message: match &resolved_name {
                            Some(n) => format!("InvokeNative {} ✓ {} ({})", norm_hash, n, rest.join(", ")),
                            None => format!("InvokeNative {} ⚠ unverified hash ({})", norm_hash, rest.join(", ")),
                        },
                    });
                    tl_n.lock().unwrap().push(SimTimelineEvent {
                        at_us: t0,
                        kind: "native".into(),
                        label,
                        detail: format!("{} ({})", norm_hash, rest.join(", ")),
                        duration_us: started.elapsed().as_micros().saturating_sub(t0 as u128).max(15) as u64,
                    });
                    natives_c.lock().unwrap().push(SimNativeCall {
                        hash: norm_hash,
                        resolved_name,
                        verified,
                        args: rest.join(", "),
                    });
                    Ok(1i64)
                })?,
            )?;
            citizen.set("ResultAsInteger", lua.create_function(|_, ()| Ok(0))?)?;
            citizen.set("ResultAsFloat", lua.create_function(|_, ()| Ok(0.0f64))?)?;
            citizen.set("ResultAsString", lua.create_function(|_, ()| Ok(""))?)?;
            citizen.set("ReturnResultAnyway", lua.create_function(|_, ()| Ok(true))?)?;
            g.set("Citizen", citizen)?;
        }

        // 6. Cfx NetEvents & Handlers
        {
            let ev_reg = events.clone();
            let register_fn = lua.create_function(move |_, (name, _cb): (String, Option<Function>)| {
                ev_reg.lock().unwrap().push(SimEventCall {
                    direction: "register".into(),
                    name,
                    args: String::new(),
                });
                Ok(())
            })?;
            g.set("RegisterNetEvent", register_fn.clone())?;
            g.set("RegisterServerEvent", register_fn.clone())?;
            g.set("AddEventHandler", register_fn)?;

            for (fn_name, dir) in [
                ("TriggerEvent", "local"),
                ("TriggerServerEvent", "server"),
                ("TriggerClientEvent", "client"),
            ] {
                let ev_c = events.clone();
                let logs_c = logs.clone();
                let tl_e = timeline.clone();
                let dir_s = dir.to_string();
                g.set(
                    fn_name,
                    lua.create_function(move |_, args: MultiValue| {
                        let mut iter = args.iter();
                        let ev_name = iter.next().map(format_lua_val).unwrap_or_default();
                        let rest = iter.map(format_lua_val).collect::<Vec<_>>().join(", ");
                        logs_c.lock().unwrap().push(SimLog {
                            level: "event".into(),
                            message: format!("{}('{}'{})", fn_name, ev_name, if rest.is_empty() { "".into() } else { format!(", {}", rest) }),
                        });
                        tl_e.lock().unwrap().push(SimTimelineEvent {
                            at_us: started.elapsed().as_micros() as u64,
                            kind: "event".into(),
                            label: format!("{}('{}')", fn_name, ev_name),
                            detail: rest.clone(),
                            duration_us: 25,
                        });
                        ev_c.lock().unwrap().push(SimEventCall {
                            direction: dir_s.clone(),
                            name: ev_name,
                            args: rest,
                        });
                        Ok(())
                    })?,
                )?;
            }
        }

        // 7. Common RDR3 / Cfx mock helpers (PlayerPedId, GetEntityCoords, StateBags, oxmysql, Framework exports)
        {
            let sql_c = sql_queries.clone();
            let logs_sql = logs.clone();
            let tl_sql = timeline.clone();
            let sql_fn = lua.create_function(move |lua, (query, params): (String, Option<Value>)| {
                let p_str = params.as_ref().map(format_lua_val).unwrap_or_else(|| "{}".into());
                let entry = format!("{}  -- params: {}", query, p_str);
                logs_sql.lock().unwrap().push(SimLog {
                    level: "sql".into(),
                    message: entry.clone(),
                });
                tl_sql.lock().unwrap().push(SimTimelineEvent {
                    at_us: started.elapsed().as_micros() as u64,
                    kind: "sql".into(),
                    label: "MySQL Query".into(),
                    detail: query,
                    duration_us: 120,
                });
                sql_c.lock().unwrap().push(entry);
                let empty = lua.create_table()?;
                Ok(empty)
            })?;

            let mysql = lua.create_table()?;
            let await_tbl = lua.create_table()?;
            await_tbl.set("await", sql_fn.clone())?;
            for m in ["query", "prepare", "scalar", "single", "insert", "update", "execute"] {
                let sub = lua.create_table()?;
                sub.set("await", sql_fn.clone())?;
                let mt = lua.create_table()?;
                let f = sql_fn.clone();
                mt.set(
                    "__call",
                    lua.create_function(move |lua, (_self, q, p): (Table, String, Option<Value>)| {
                        f.call::<Table>((q, p)).map(|t| t).or_else(|_| lua.create_table())
                    })?,
                )?;
                sub.set_metatable(Some(mt));
                mysql.set(m, sub)?;
            }
            g.set("MySQL", mysql)?;
        }

        lua.load(
            r#"
            function PlayerPedId() return 101 end
            function PlayerId() return 1 end
            function GetEntityCoords(ent) return vector3(-365.4, 791.2, 116.1) end
            function DoesEntityExist(ent) return true end
            function DoesBlipExist(b) return true end
            function RequestModel(m) return true end
            function HasModelLoaded(m) return true end
            function CreatePed(...) return 201 end
            function CreateObject(...) return 301 end
            function CreateVehicle(...) return 401 end
            function BlipAddForCoords(...) return 501 end
            function SetBlipSprite(...) end
            function RemoveBlip(...) end
            function DeleteEntity(...) end
            function UiPromptRegisterBegin() return 601 end
            function UiPromptSetControlAction(...) end
            function UiPromptSetText(...) end
            function UiPromptSetHoldMode(...) end
            function UiPromptRegisterEnd(...) end
            function UiPromptDelete(...) end
            function SetNuiFocus(...) end
            function SendNUIMessage(payload) print("[NUI] SendNUIMessage dispatched") end
            function RegisterNUICallback(name, cb) end
            function CreateVarString(p0, p1, str) return str end

            GlobalState = {}
            LocalPlayer = { state = {} }
            function Player(src) return { state = {} } end
            function Entity(ent) return { state = { set = function(self, k, v) self[k] = v end } } end

            -- Mock RedM Frameworks (Feather, VORP, BCC-Utils, RSG-Core, RedEM:RP)
            local mockExports = {
                ['feather-sql'] = {
                    query = function(_, q, p) return MySQL.query.await(q, p) end,
                    single = function(_, q, p) return MySQL.single.await(q, p) end,
                    scalar = function(_, q, p) return MySQL.scalar.await(q, p) end,
                    insert = function(_, q, p) return MySQL.insert.await(q, p) end,
                    update = function(_, q, p) return MySQL.update.await(q, p) end,
                    execute = function(_, q, p) return MySQL.execute.await(q, p) end,
                },
                ['feather-core'] = {
                    AwaitReady = function() return { ok = true, value = true } end,
                    RequireSession = function(_, src) return { ok = true, value = { source = src or 1, characterId = 'char-scout-01' } } end,
                    GetAccountContext = function(_, src) return { ok = true, value = { accountId = 'acc-scout-01', source = src or 1 } } end,
                },
                ['feather-menu'] = {
                    initiate = function()
                        return {
                            RegisterMenu = function(_, id)
                                return {
                                    RegisterPage = function(_, pid)
                                        return { RegisterElement = function() return { update = function() end, UnRegister = function() end } end }
                                    end,
                                    Open = function() print("[FeatherMenu] Opened menu " .. tostring(id)) end,
                                    Close = function() end,
                                }
                            end
                        }
                    end
                },
                ['vorp_core'] = {
                    GetCore = function()
                        return {
                            getUser = function(src)
                                return {
                                    getUsedCharacter = {
                                        charIdentifier = 42,
                                        identifier = 'steam:1100001scout',
                                        firstname = 'Arthur',
                                        lastname = 'Scout',
                                        job = 'sheriff',
                                        jobGrade = 2,
                                        money = 250.0,
                                        gold = 5.0,
                                        addCurrency = function(curr, amt) print(string.format("[VORP] addCurrency(%d, %.2f)", curr, amt)) end,
                                        removeCurrency = function(curr, amt) print(string.format("[VORP] removeCurrency(%d, %.2f)", curr, amt)) end,
                                    }
                                }
                            end,
                            NotifyLeft = function(src, title, msg) print("[VORP NotifyLeft] " .. tostring(title) .. ": " .. tostring(msg)) end,
                            NotifyTip = function(src, msg) print("[VORP NotifyTip] " .. tostring(msg)) end,
                            NotifyObjective = function(src, msg) print("[VORP NotifyObjective] " .. tostring(msg)) end,
                        }
                    end
                },
                ['vorp_inventory'] = {
                    addItem = function(_, src, item, qty) print("[VORP Inv] addItem " .. tostring(item) .. " x" .. tostring(qty)) return true end,
                    subItem = function(_, src, item, qty) print("[VORP Inv] subItem " .. tostring(item) .. " x" .. tostring(qty)) return true end,
                    canCarryItem = function(_, src, item, qty, cb) if cb then cb(true) end return true end,
                    registerUsableItem = function(_, item, cb) print("[VORP Inv] registered usable item: " .. tostring(item)) end,
                },
                ['bcc-utils'] = {
                    initiate = function()
                        return {
                            Prompt = {
                                SetupPromptGroup = function()
                                    return {
                                        RegisterPrompt = function(_, text)
                                            return {
                                                HasCompleted = function() return false end,
                                                DeletePrompt = function() end,
                                                TogglePrompt = function() end,
                                            }
                                        end,
                                        ShowGroup = function() end,
                                    }
                                end
                            },
                            Blips = {
                                SetBlip = function(_, name) return { Remove = function() end, AddRadius = function() end, Get = function() return 501 end } end,
                            },
                            RPC = {
                                Register = function(_, name, fn) print("[BCC RPC] Registered " .. tostring(name)) end,
                                Call = function(_, name, data, cb) print("[BCC RPC] Call " .. tostring(name)) if cb then cb({ ok = true }) end end,
                                CallAsync = function(_, name) print("[BCC RPC] CallAsync " .. tostring(name)) return { ok = true } end,
                            },
                            Objects = { Create = function() return { Remove = function() end } end },
                        }
                    end
                },
                ['rsg-core'] = {
                    GetCoreObject = function()
                        return {
                            Functions = {
                                GetPlayer = function(src)
                                    return {
                                        PlayerData = {
                                            citizenid = 'SCOUT001',
                                            charinfo = { firstname = 'Arthur', lastname = 'Scout' },
                                            job = { name = 'vallaw', grade = { level = 1 } },
                                            money = { cash = 150, bank = 500 },
                                        }
                                    }
                                end,
                                Notify = function(src, msg) print("[RSG Notify] " .. tostring(msg)) end,
                                CreateCallback = function(name) print("[RSG Callback] Registered " .. tostring(name)) end,
                                TriggerCallback = function(name, cb) if cb then cb(true) end end,
                            }
                        }
                    end
                },
                ['redem_roleplay'] = {
                    RedEM = function()
                        return {
                            GetPlayer = function(src)
                                return { identifier = 'steam:1100001scout', charid = 1, money = 100, gold = 2 }
                            end
                        }
                    end
                }
            }

            exports = setmetatable(mockExports, {
                __call = function(_, name, fn) print("[Export] Registered export: " .. tostring(name)) end,
                __index = function(_, key)
                    return setmetatable({}, {
                        __index = function(_, fnName)
                            return function(...)
                                print(string.format("[Export Mock] exports['%s']:%s(...)", tostring(key), tostring(fnName)))
                                return { ok = true }
                            end
                        end
                    })
                end
            })
            "#,
        )
        .exec()?;

        Ok(())
    })();

    let build_resmon = |n_count: usize, e_count: usize, s_count: usize| -> SimResmonProfile {
        let waits = wait_samples.lock().unwrap().clone();
        let threads = *thread_count.lock().unwrap();
        let wait_zero_ticks = waits.iter().filter(|&&w| w <= 5).count();
        let min_wait_ms = waits.iter().copied().min().unwrap_or(1000);
        let avg_wait_ms = if waits.is_empty() {
            1000.0
        } else {
            waits.iter().map(|&w| w as f64).sum::<f64>() / waits.len() as f64
        };

        let mut est = 0.005 + (threads as f64) * 0.004 + (n_count as f64) * 0.003;
        if wait_zero_ticks > 0 {
            est += (wait_zero_ticks as f64) * 0.042 + (n_count as f64) * 0.011;
        } else if avg_wait_ms < 100.0 {
            est += 0.028;
        }
        est = (est * 1000.0).round() / 1000.0;

        let rating = if est <= 0.02 {
            "excellent"
        } else if est <= 0.06 {
            "good"
        } else if est <= 0.15 {
            "heavy"
        } else {
            "critical"
        }
        .to_string();

        let mut advice = Vec::new();
        if wait_zero_ticks > 0 {
            advice.push(format!(
                "Detected {} tight Wait(0) tick(s). Use adaptive sleep (Wait(1000) when far, Wait(0) only near target).",
                wait_zero_ticks
            ));
        } else if threads > 0 {
            advice.push(format!(
                "Clean idle sleep detected (avg {:.0}ms across {} thread(s)) — ideal ~0.00–0.01ms idle resmon!",
                avg_wait_ms, threads
            ));
        } else {
            advice.push("Event-driven script with 0 polling threads — optimal 0.00ms idle resmon.".into());
        }
        if n_count > 0 {
            advice.push(format!(
                "Invoked {} RDR3 native(s); cache PlayerPedId() & vector3 coords outside hot loops.",
                n_count
            ));
        }
        if s_count > 0 {
            advice.push(format!(
                "Executed {} SQL query(ies); prefer MySQL.prepare.await with indexed columns.",
                s_count
            ));
        }

        SimResmonProfile {
            estimated_ms: est,
            rating,
            thread_count: threads,
            wait_zero_ticks,
            min_wait_ms,
            avg_wait_ms: (avg_wait_ms * 10.0).round() / 10.0,
            native_calls: n_count,
            event_calls: e_count,
            sql_calls: s_count,
            advice,
        }
    };

    if let Err(err) = setup_result {
        let n_vec = natives.lock().unwrap().clone();
        let e_vec = events.lock().unwrap().clone();
        let s_vec = sql_queries.lock().unwrap().clone();
        let resmon = build_resmon(n_vec.len(), e_vec.len(), s_vec.len());
        return SimResult {
            ok: false,
            duration_ms: started.elapsed().as_millis() as u64,
            logs: logs.lock().unwrap().clone(),
            events: e_vec,
            natives: n_vec,
            sql_queries: s_vec,
            timeline: timeline.lock().unwrap().clone(),
            resmon,
            error: Some(format!("Simulator init error: {}", err)),
        };
    }

    let preprocessed = preprocess_cfx_backticks(source);
    let exec_res = lua.load(&preprocessed).set_name(file_name).exec();

    let (ok, error) = match exec_res {
        Ok(()) => (true, None),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("__SCOUT_SIM_LOOP_STOP__") {
                (true, None)
            } else {
                logs.lock().unwrap().push(SimLog {
                    level: "error".into(),
                    message: msg.clone(),
                });
                (false, Some(msg))
            }
        }
    };

    let mut tl = timeline.lock().unwrap().clone();
    tl.sort_by_key(|ev| ev.at_us);
    let n_vec = natives.lock().unwrap().clone();
    let e_vec = events.lock().unwrap().clone();
    let s_vec = sql_queries.lock().unwrap().clone();
    let resmon = build_resmon(n_vec.len(), e_vec.len(), s_vec.len());

    let result = SimResult {
        ok,
        duration_ms: started.elapsed().as_millis() as u64,
        logs: logs.lock().unwrap().clone(),
        events: e_vec,
        natives: n_vec,
        sql_queries: s_vec,
        timeline: tl,
        resmon,
        error,
    };
    result
}

fn format_lua_val(v: &Value) -> String {
    match v {
        Value::Nil => "nil".into(),
        Value::Boolean(b) => b.to_string(),
        Value::Integer(i) => i.to_string(),
        Value::Number(n) => format!("{}", n),
        Value::String(s) => s.to_string_lossy().to_string(),
        Value::Table(_) => "<table>".into(),
        Value::Function(_) => "<function>".into(),
        _ => "<userdata>".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulates_redm_lua_with_backticks_frameworks_and_natives() {
        let code = r#"
local VORPcore = exports.vorp_core:GetCore()
local horse = `a_c_horse_arabian_white`
print('Horse hash:', horse)
local prompt = Citizen.InvokeNative(0x04F97DE45A519419)
local user = VORPcore.getUser(1)
user.getUsedCharacter.addCurrency(0, 50)
TriggerServerEvent('scout:testEvent', horse)
CreateThread(function()
    while true do
        local dist = #(GetEntityCoords(PlayerPedId()) - vector3(-365.4, 791.2, 116.1))
        Wait(1000)
    end
end)
"#;
        let res = run_headless_lua("scout_test", "client.lua", code, None);
        assert!(res.ok, "expected clean sim, got {:?}", res.error);
        assert_eq!(res.natives.len(), 1);
        assert_eq!(res.natives[0].hash, "0x04F97DE45A519419");
        assert!(res.events.iter().any(|e| e.name == "scout:testEvent"));
        assert!(res.logs.iter().any(|l| l.message.contains("Horse hash:")));
    }
}
