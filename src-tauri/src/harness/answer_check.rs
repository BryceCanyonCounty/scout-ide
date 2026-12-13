//! Checks the natives a reply names against RedLookup before the user sees it.
//!
//! Every model, large or small, sometimes writes a native that does not exist: a plausible
//! name (`GetVehicleParent`), or a hash made of random digits. RedLookup knows every real one,
//! so a reply can be checked without asking a model anything. When a reply names something
//! that is not there, the model gets one chance to write it again, told exactly which names
//! are wrong and which real ones are closest. Whatever is still wrong after that is pointed
//! out to the user under the reply.
//!
//! What counts as "names a native":
//! - a 16-digit hash (`0x283978A15512B2FE`);
//! - a name in capitals that starts the way natives do (`DETACH_VEHICLE_FROM_TRAIN`);
//! - a call-style name of three words or more that starts the way natives do
//!   (`GetVehicleParent`);
//! - a hash given as the hash of a native it does not belong to
//!   (`SET_PED_ONTO_MOUNT` (`0xE7E11B8DCBED1058`), which is `GET_MOUNT`): the worst slip of
//!   all, since the script then calls a different native without a word of warning.
//!
//! Not doubted: anything the user wrote or Scout read this turn, and any name found in the
//! open folder (the user's own functions look just like natives); names the reply itself
//! defines; methods (`Core.GetUser`); older names of real natives; and names the reply
//! mentions only to say they do not exist.

use crate::redlookup::RedLookupEngine;
use crate::workspace::search_in_workspace;
use once_cell::sync::Lazy;
use regex::Regex;
use std::path::Path;

static RE_HASH: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b0[xX][0-9A-Fa-f]{16}\b").unwrap());
static RE_CAPITALS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b_?[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+\b").unwrap());
static RE_CALL_STYLE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b_?[A-Z][a-z]+(?:[A-Z0-9][a-z0-9]*)+\b").unwrap());
/// A native's name with a hash right after it: `NAME` (`0x...`), NAME 0x..., NAME, hash 0x...
static RE_NAME_THEN_HASH: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"\b(_?[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)\b[`'"]?(?:[\s(,:=\-]|hash)*[`'"]?(0[xX][0-9A-Fa-f]{6,16})\b"#).unwrap()
});
/// A hash with the native's name in a comment on the same line: `InvokeNative(0x..., ped) -- NAME`.
static RE_HASH_THEN_COMMENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b(0[xX][0-9A-Fa-f]{16})\b[^\n]*?--\s*`?(_?[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)\b").unwrap()
});

/// The first word of nearly every native. A name in capitals or call style that starts with
/// one of these claims to be a native; one that does not (`WEAPON_REVOLVER_CATTLEMAN`,
/// `MyHelper`) is something else and is left alone.
const NATIVE_FIRST_WORDS: &[&str] = &[
    "GET", "SET", "IS", "HAS", "DOES", "CREATE", "DELETE", "TASK", "NETWORK", "ADD", "REMOVE", "CLEAR", "ATTACH",
    "DETACH", "REQUEST", "START", "STOP", "ENABLE", "DISABLE", "FORCE", "PLAY", "CAN", "APPLY", "RESET", "FREEZE",
    "GIVE", "DESTROY", "DRAW", "DISPLAY", "HIDE", "ACTIVATE", "TOGGLE", "UPDATE", "RELEASE", "ARE",
];

/// Values for native arguments that start like a native and are not one
/// (`ADD_REASON_DEFAULT`, `REMOVE_REASON_DEFAULT`).
const VALUE_PREFIXES: &[&str] = &["ADD_REASON_", "REMOVE_REASON_"];

/// Functions of the Cfx Lua runtime that look like natives and are not in RedLookup.
const RUNTIME_FUNCTIONS: &[&str] = &[
    "createthread",
    "settimeout",
    "cleartimeout",
    "getplayeridentifiers",
    "getplayers",
    "addeventhandler",
    "removeeventhandler",
];

/// The most doubts one reply is corrected for. More than this and the list stops helping.
const MAX_DOUBTS: usize = 8;

/// Something a reply names as a native that RedLookup does not have.
#[derive(Debug, Clone, PartialEq)]
pub struct Doubt {
    /// As the reply wrote it.
    pub written: String,
    pub is_hash: bool,
    /// Real natives with the most similar names, best first, each as a line the model can
    /// write a call from (name, hash, parameters). For a hash given for the wrong native,
    /// that native as it really is. Empty for a hash no native has.
    pub close: Vec<String>,
    /// The native this hash was given as the hash of, when it is not.
    pub given_for: Option<String>,
}

/// A hash as digits only, without `0x` or leading zeros, in capitals.
fn hash_digits(hash: &str) -> String {
    hash.trim_start_matches("0x").trim_start_matches("0X").trim_start_matches('0').to_ascii_uppercase()
}

/// Lowercase, no underscores: `GET_TRAIN_CARRIAGE`, `_GetTrainCarriage` and
/// `GetTrainCarriage` all become `gettraincarriage`.
fn plain(name: &str) -> String {
    name.chars().filter(|c| *c != '_').collect::<String>().to_ascii_lowercase()
}

/// The words of a name: `GET_VEHICLE_PARENT` and `GetVehicleParent` both give
/// `["get", "vehicle", "parent"]`.
fn words_of(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let capitals_only = !name.chars().any(|c| c.is_ascii_lowercase());
    for ch in name.chars() {
        let new_word = ch == '_' || (!capitals_only && ch.is_ascii_uppercase());
        if new_word && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        if ch != '_' {
            current.push(ch.to_ascii_lowercase());
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn starts_like_a_native(name: &str) -> bool {
    words_of(name)
        .first()
        .is_some_and(|w| NATIVE_FIRST_WORDS.contains(&w.to_ascii_uppercase().as_str()))
}

/// True when `longer` is `shorter` with exactly one word added somewhere.
fn one_word_more(longer: &[String], shorter: &[String]) -> bool {
    longer.len() == shorter.len() + 1
        && (0..longer.len()).any(|skip| {
            longer.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, w)| w).eq(shorter.iter())
        })
}

/// True when `written` is a real native's name give or take one word. RedM still accepts
/// many older names that RedLookup does not list, and they differ from today's name by a word
/// (`CreateVarString` is `VAR_STRING`, `TaskStartScenarioInPlace` is
/// `TASK_START_SCENARIO_IN_PLACE_HASH`). A made-up name is rarely that close to a real one.
fn close_to_a_native(written: &str, redlookup: &RedLookupEngine) -> bool {
    let words = words_of(written);
    if words.len() < 3 {
        return false;
    }
    // A native with one word more than was written.
    let longer = redlookup.natives_with_words(&words).unwrap_or_default();
    if longer.iter().any(|name| one_word_more(&words_of(name), &words)) {
        return true;
    }
    // A native with one word fewer.
    (0..words.len()).any(|skip| {
        let fewer: Vec<String> = words.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, w)| w.clone()).collect();
        redlookup
            .natives_with_words(&fewer)
            .unwrap_or_default()
            .iter()
            .any(|name| words_of(name) == fewer)
    })
}

/// True when the reply only brings the name up to say it is not real ("there is no
/// `DETACH_CARRIAGE` native"): correcting that would be correcting a true statement.
fn only_denied(reply: &str, at: usize) -> bool {
    let before = &reply[..at];
    let start = before.rfind(['\n', '.', ';']).map(|i| i + 1).unwrap_or(0);
    let lead = before[start..].to_lowercase();
    [
        " no ", "no native", "not ", "n't", "never", "nonexistent", "non-existent", "made up", "made-up", "invented",
        "instead of", "rather than", "there is no", "there's no",
    ]
    .iter()
    .any(|sign| lead.contains(sign) || lead.starts_with(sign.trim_start()))
}

/// True when the reply itself defines `name` as a function.
fn defined_in(reply: &str, name: &str) -> bool {
    reply.contains(&format!("function {}", name))
        || reply.contains(&format!("{} = function", name))
        || reply.contains(&format!("{}=function", name))
}

/// What `reply` names as a native that RedLookup does not have, in the order written.
///
/// `known` is everything the model was given this turn (the request, the open file, tool
/// results): a name found there is the user's or RedLookup's, not something the model made up.
pub fn doubtful_natives(reply: &str, known: &str, redlookup: &RedLookupEngine) -> Vec<Doubt> {
    // With no reference data nothing can be called unknown.
    if !redlookup.has_data() {
        return Vec::new();
    }
    let mut doubts: Vec<Doubt> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut consider = |written: &str, at: usize, is_hash: bool| {
        let key = plain(written);
        if seen.contains(&key) {
            return;
        }
        seen.push(key.clone());
        if doubts.len() >= MAX_DOUBTS || known.contains(written) || only_denied(reply, at) {
            return;
        }
        let real = if is_hash {
            matches!(redlookup.lookup_exact(written), Ok(Some(_)))
        } else {
            RUNTIME_FUNCTIONS.contains(&key.as_str())
                || redlookup.native_named(written).unwrap_or(true)
                || close_to_a_native(written, redlookup)
        };
        if real {
            return;
        }
        let close = if is_hash {
            Vec::new()
        } else {
            redlookup
                .search(&words_of(written).join(" "), Some("native"), None, 3)
                .map(|found| found.iter().map(|e| e.one_line(0)).collect())
                .unwrap_or_default()
        };
        doubts.push(Doubt { written: written.to_string(), is_hash, close, given_for: None });
    };

    // In the order they appear, whichever kind they are.
    let mut found: Vec<(usize, &str, bool)> = Vec::new();
    for m in RE_HASH.find_iter(reply) {
        found.push((m.start(), m.as_str(), true));
    }
    for m in RE_CAPITALS.find_iter(reply) {
        let name = m.as_str();
        // `_SET_RANDOM_F*` stands for a family of names, and `SET_TIMEcycle` is not all capitals.
        let after = &reply[m.end()..];
        if after.starts_with(|c: char| c == '*' || c == '…' || c.is_ascii_lowercase()) || after.starts_with("...") {
            continue;
        }
        // Two-word names in capitals are mostly people's own constants (`UPDATE_INTERVAL`).
        let long_enough = words_of(name).len() >= 3;
        let a_value = VALUE_PREFIXES.iter().any(|p| name.trim_start_matches('_').starts_with(p));
        if long_enough && !a_value && starts_like_a_native(name) {
            found.push((m.start(), name, false));
        }
    }
    for m in RE_CALL_STYLE.find_iter(reply) {
        let method = reply[..m.start()].ends_with(['.', ':']);
        // Two-word names (`GetValue`, `GiveItem`, `AddItem`) are what people call their own
        // helpers; made-up natives are longer.
        let long_enough = words_of(m.as_str()).len() >= 3;
        if !method && long_enough && starts_like_a_native(m.as_str()) && !defined_in(reply, m.as_str()) {
            found.push((m.start(), m.as_str(), false));
        }
    }
    found.sort_by_key(|(at, _, _)| *at);
    for (at, written, is_hash) in found {
        consider(written, at, is_hash);
    }

    // A real name next to a hash that is not its own.
    let pairs = RE_NAME_THEN_HASH
        .captures_iter(reply)
        .map(|c| (c.get(0).unwrap(), c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
        .chain(
            RE_HASH_THEN_COMMENT
                .captures_iter(reply)
                .map(|c| (c.get(0).unwrap(), c.get(2).unwrap().as_str(), c.get(1).unwrap().as_str())),
        );
    for (whole, name, hash) in pairs {
        if known.contains(whole.as_str()) || only_denied(reply, whole.start()) {
            continue;
        }
        let real = redlookup.natives_named(name).unwrap_or_default();
        if real.is_empty() || real.iter().any(|e| hash_digits(&e.hash_hex) == hash_digits(hash)) {
            continue;
        }
        let close: Vec<String> = real.iter().map(|e| e.one_line(0)).collect();
        if let Some(known_doubt) = doubts.iter_mut().find(|d| d.written.eq_ignore_ascii_case(hash)) {
            // Already doubted as a hash no native has: say whose hash it was meant to be.
            known_doubt.given_for.get_or_insert_with(|| name.to_string());
            if known_doubt.close.is_empty() {
                known_doubt.close = close;
            }
        } else if doubts.len() < MAX_DOUBTS {
            doubts.push(Doubt { written: hash.to_string(), is_hash: true, close, given_for: Some(name.to_string()) });
        }
    }
    doubts
}

/// True when two paths name one file, whether each is written in full or from the open folder.
fn same_file(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.replace('\\', "/").to_ascii_lowercase();
    let (a, b) = (norm(a), norm(b));
    a.ends_with(&b) || b.ends_with(&a)
}

/// What a Lua file just written names as a native that is neither one nor the user's own:
/// names no other file in the open folder has, and hashes given for the wrong native.
/// (Hashes no native has are the linter's to report.)
pub fn doubtful_natives_in_file(
    content: &str,
    file_path: &str,
    workspace_root: Option<&str>,
    redlookup: &RedLookupEngine,
) -> Vec<Doubt> {
    let same_file = |other: &str| same_file(other, file_path);
    let mut doubts = doubtful_natives(content, "", redlookup);
    doubts.retain(|d| !d.is_hash || d.given_for.is_some());
    if let Some(root) = workspace_root.map(str::trim).filter(|r| !r.is_empty()) {
        doubts.retain(|d| {
            d.is_hash
                || search_in_workspace(Path::new(root), &d.written, 6, true, false, None)
                    .iter()
                    .all(|hit| same_file(&hit.file_path))
        });
    }
    doubts
}

pub fn listed(doubts: &[Doubt]) -> String {
    doubts
        .iter()
        .map(|d| {
            if let Some(name) = &d.given_for {
                let real: Vec<String> = d.close.iter().map(|line| format!("    {}", line)).collect();
                format!("- `{}` is not the hash of `{}`. The real one:\n{}", d.written, name, real.join("\n"))
            } else if d.is_hash {
                format!("- `{}`: no native has this hash", d.written)
            } else if d.close.is_empty() {
                format!("- `{}`: not a native, and nothing close to it exists", d.written)
            } else {
                let close: Vec<String> = d.close.iter().map(|line| format!("    {}", line)).collect();
                format!("- `{}`: not a native. Closest real natives:\n{}", d.written, close.join("\n"))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the model is told when its reply names natives that do not exist.
pub fn correction_request(doubts: &[Doubt]) -> String {
    format!(
        "(Scout IDE check) Your answer names things that are not in RedLookup, so they are not real RedM natives:\n{}\n\n\
         Write your whole answer again for the user. Use only natives that exist: ones from RedLookup results in \
         this chat, or ones you look up now. If no native does what the user wants, say that plainly instead of \
         inventing one. Do not mention this check.",
        listed(doubts)
    )
}

/// What the user is told, under the reply, about names that are still not in RedLookup.
pub fn user_note(doubts: &[Doubt]) -> String {
    let names: Vec<String> = doubts
        .iter()
        .map(|d| match &d.given_for {
            Some(name) => format!("`{}` (given as the hash of `{}`, which it is not)", d.written, name),
            None => format!("`{}`", d.written),
        })
        .collect();
    format!(
        "\n\n---\n_Scout could not find {} in RedLookup, so {} may not be real. Check before you use {}: {}._",
        if names.len() == 1 { "this" } else { "these" },
        if names.len() == 1 { "it" } else { "they" },
        if names.len() == 1 { "it" } else { "them" },
        names.join(", ")
    )
}

/// One turn's review of the final reply: at most one correction, then a note to the user.
#[derive(Default)]
pub struct AnswerReview {
    /// The model has already been asked to correct a reply in this turn.
    corrected: bool,
    /// Everything the model was given this turn. See `doubtful_natives`.
    known: String,
}

/// What to do with a reply the model wants to end the turn with.
pub enum Reviewed {
    /// Show this to the user (the reply, with a note when something is still doubtful).
    Show(String),
    /// Do not show it: send the model this message and let it answer again.
    Correct(String),
}

impl AnswerReview {
    /// Text the model was given: its names are not the model's inventions.
    pub fn given(&mut self, text: &str) {
        // Plenty for a turn's requests and results; a runaway turn must not grow this forever.
        if self.known.len() < 2_000_000 {
            self.known.push_str(text);
            self.known.push('\n');
        }
    }

    /// `workspace_root` is the open folder: a name found in its files is the user's own,
    /// unless the only files that have it are ones this turn wrote (`written_this_turn`):
    /// a made-up native does not become real by being saved first.
    /// `can_retry` is false when the turn has no step left for another answer.
    pub fn check(
        &mut self,
        reply: String,
        redlookup: &RedLookupEngine,
        workspace_root: Option<&str>,
        written_this_turn: &[String],
        can_retry: bool,
    ) -> Reviewed {
        let mut doubts = doubtful_natives(&reply, &self.known, redlookup);
        if let Some(root) = workspace_root.map(str::trim).filter(|r| !r.is_empty()) {
            doubts.retain(|d| {
                d.is_hash
                    || search_in_workspace(Path::new(root), &d.written, 8, true, false, None)
                        .iter()
                        .all(|hit| written_this_turn.iter().any(|mine| same_file(&hit.file_path, mine)))
            });
        }
        if doubts.is_empty() {
            return Reviewed::Show(reply);
        }
        if self.corrected || !can_retry {
            let note = user_note(&doubts);
            return Reviewed::Show(reply + &note);
        }
        self.corrected = true;
        Reviewed::Correct(correction_request(&doubts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> std::sync::Arc<RedLookupEngine> {
        super::super::fixture_engine()
    }

    fn written(doubts: &[Doubt]) -> Vec<&str> {
        doubts.iter().map(|d| d.written.as_str()).collect()
    }

    #[test]
    fn names_are_split_into_words_either_way() {
        assert_eq!(words_of("GET_VEHICLE_PARENT"), vec!["get", "vehicle", "parent"]);
        assert_eq!(words_of("_GetVehicleParent"), vec!["get", "vehicle", "parent"]);
        assert_eq!(plain("_GET_TRAIN_CAR"), plain("GetTrainCar"));
        assert!(starts_like_a_native("DetachVehicleFromTrain") && starts_like_a_native("_SET_TRAIN_HALT"));
        let w = |s: &str| words_of(s);
        assert!(one_word_more(&w("TASK_START_SCENARIO_IN_PLACE_HASH"), &w("TaskStartScenarioInPlace")));
        assert!(one_word_more(&w("CreateVarString"), &w("VAR_STRING")));
        assert!(!one_word_more(&w("SET_TRAIN_SPEED"), &w("SetVehicleSpeed")));
        assert!(!starts_like_a_native("WEAPON_REVOLVER_CATTLEMAN") && !starts_like_a_native("MyHelper"));
    }

    #[test]
    fn invented_natives_are_caught_and_real_ones_are_not() {
        let rl = engine();
        let reply = "Detach it with `DETACH_VEHICLE_FROM_TRAIN`, then:\n```lua\nlocal parent = GetVehicleParent(carriage)\n\
                     local car = GetTrainCarriage(train, 1)\nSetTrainSpeed(train, 5.0)\n\
                     Citizen.InvokeNative(0xA945287E6C6F2D63, car, parent)\n\
                     Citizen.InvokeNative(0x283978A15512B2FE, ped, true)\n```\nSee also `_DETACH_WAGON_ENTITY_FROM_TRAIN` and `SET_TRAIN_HALT`.";
        let doubts = doubtful_natives(reply, "", &rl);
        assert_eq!(written(&doubts), vec!["DETACH_VEHICLE_FROM_TRAIN", "GetVehicleParent", "0xA945287E6C6F2D63"]);
        // The closest real native is offered, so the model has something true to write.
        assert!(doubts[0].close.iter().any(|l| l.starts_with("_DETACH_WAGON_ENTITY_FROM_TRAIN 0x54CBDD6E1B4CB4DF (")), "{:?}", doubts[0].close);
        assert!(doubts[2].is_hash && doubts[2].close.is_empty());
    }

    #[test]
    fn the_users_own_names_and_plain_lua_are_left_alone() {
        let rl = engine();
        let reply = "```lua\nlocal function GetJobGrade(src) return 1 end\nCreateThread(function()\n  Wait(0)\n  \
                     local user = Core.GetUser(src)\n  local n = exports.vorp_core:GetCore()\n  SetWagonCouplingLocked(src, 5)\n  \
                     GiveWeaponToPed(ped, `WEAPON_REVOLVER_CATTLEMAN`, 10, true, true)\n  GetJobGrade(src)\nend)\n```\n\
                     There is no `DETACH_CARRIAGE_NOW` native in RedM.";
        // SetWagonCouplingLocked is in the user's file, so it is theirs.
        let doubts = doubtful_natives(reply, "function SetWagonCouplingLocked(src, amount)", &rl);
        assert!(doubts.is_empty(), "{:?}", written(&doubts));
        // Without the user's file to go by, it is the one doubtful name.
        assert_eq!(written(&doubtful_natives(reply, "", &rl)), vec!["SetWagonCouplingLocked"]);
        assert!(doubtful_natives("-- _SET_RANDOM_F* (see the natives list)", "", &rl).is_empty());
        // Constants and argument values that only start like a native are not natives.
        let values = "Pass `ADD_REASON_DEFAULT`, wait `UPDATE_INTERVAL` ms, then run `CREATE_SQL`.";
        assert!(doubtful_natives(values, "", &rl).is_empty());
    }

    #[test]
    fn a_hash_given_for_the_wrong_native_is_caught() {
        let rl = engine();
        // 0xE7E11B8DCBED1058 is GET_MOUNT; 0xC6F43D0E is the server's ADD_BLIP_FOR_COORD.
        let reply = "Add it with `BLIP_ADD_FOR_COORDS` (`0xC6F43D0E`).\n```lua\n\
                     Citizen.InvokeNative(0xE7E11B8DCBED1058, horse, playerPed) -- _SET_PED_AS_TEMP_PLAYER_HORSE\n```";
        let doubts = doubtful_natives(reply, "", &rl);
        assert_eq!(written(&doubts), vec!["0xC6F43D0E", "0xE7E11B8DCBED1058"]);
        assert_eq!(doubts[0].given_for.as_deref(), Some("BLIP_ADD_FOR_COORDS"));
        assert!(doubts[0].close[0].starts_with("BLIP_ADD_FOR_COORDS 0x554D9D53F696D002"), "{:?}", doubts[0].close);
        let ask = correction_request(&doubts);
        assert!(ask.contains("`0xC6F43D0E` is not the hash of `BLIP_ADD_FOR_COORDS`. The real one:\n    BLIP_ADD_FOR_COORDS 0x554D9D53F696D002"), "{ask}");
        assert!(user_note(&doubts).contains("given as the hash of `SET_PED_AS_TEMP_PLAYER_HORSE`") || user_note(&doubts).contains("given as the hash of `_SET_PED_AS_TEMP_PLAYER_HORSE`"));
        // The right pairs pass, written any of the usual ways, and a native with a server twin too.
        let fine = "`BLIP_ADD_FOR_COORDS` (`0x554D9D53F696D002`), _SET_BLIP_NAME 0x9CB1A1623062F402, and\n\
                    Citizen.InvokeNative(0xD0FB093A4CDB932C, train, 1) -- GET_TRAIN_CARRIAGE\n\
                    `REMOVE_BLIP` (`0xD8C3C1CD`) on the server, `REMOVE_BLIP` (`0xF2C3C9DA47AAA54A`) on the client.";
        assert!(doubtful_natives(fine, "", &rl).is_empty(), "{:?}", written(&doubtful_natives(fine, "", &rl)));
    }

    #[test]
    fn a_written_file_is_checked_against_the_rest_of_the_folder() {
        let rl = engine();
        let folder = std::env::temp_dir().join(format!("scout_answer_file_{}", std::process::id()));
        std::fs::create_dir_all(folder.join("client")).unwrap();
        std::fs::write(folder.join("shared.lua"), "function GetStableHorseFor(src) return nil end\n").unwrap();
        let written_file = "local horse = GetStableHorseFor(src)\nlocal parent = GetVehicleParentTrain(horse)\n\
                            Citizen.InvokeNative(0x1234567890ABCDEF, horse)\n";
        std::fs::write(folder.join("client").join("main.lua"), written_file).unwrap();
        let root = folder.to_string_lossy().to_string();
        let doubts = doubtful_natives_in_file(written_file, "client/main.lua", Some(&root), &rl);
        // The user's own function (in shared.lua) is fine; the unknown hash is the linter's.
        assert_eq!(written(&doubts), vec!["GetVehicleParentTrain"]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn older_names_of_real_natives_are_not_doubted() {
        let rl = engine();
        let reply = "```lua\nlocal str = CreateVarString(10, 'LITERAL_STRING', 'Open')\nTaskStartScenarioInPlace(ped, scenario, 0, true)\n```";
        assert!(doubtful_natives(reply, "", &rl).is_empty());
        // One word swapped for another is a different native, not an older name.
        assert_eq!(written(&doubtful_natives("Call `SetVehicleSpeedNow(veh, 5.0)`.", "", &rl)), vec!["SetVehicleSpeedNow"]);
    }

    #[test]
    fn one_correction_then_a_note_for_the_user() {
        let rl = engine();
        let mut review = AnswerReview::default();
        let bad = "Use `GetVehicleParent(carriage)`.".to_string();
        let Reviewed::Correct(ask) = review.check(bad.clone(), &rl, None, &[], true) else { panic!("should ask for a correction") };
        assert!(ask.contains("`GetVehicleParent`: not a native") && ask.contains("Write your whole answer again"), "{ask}");
        // Still wrong the second time: shown, with the names pointed out.
        let Reviewed::Show(shown) = review.check(bad.clone(), &rl, None, &[], true) else { panic!("should show the reply") };
        assert!(shown.starts_with("Use `GetVehicleParent(carriage)`.") && shown.contains("Scout could not find this in RedLookup"), "{shown}");
        // A clean reply passes untouched, before or after a correction.
        let good = "Use `GET_TRAIN_CARRIAGE` (`0xD0FB093A4CDB932C`).".to_string();
        assert!(matches!(AnswerReview::default().check(good.clone(), &rl, None, &[], true), Reviewed::Show(s) if s == good));
        assert!(matches!(review.check(good.clone(), &rl, None, &[], true), Reviewed::Show(s) if s == good));
        // With no step left to answer again, the note goes on straight away.
        assert!(matches!(AnswerReview::default().check(bad.clone(), &rl, None, &[], false), Reviewed::Show(s) if s.contains("could not find")));
        // A name that is in the user's open folder is theirs.
        let folder = std::env::temp_dir().join(format!("scout_answer_ws_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("shared.lua"), "function GetVehicleParent(v) return v end\n").unwrap();
        let root = folder.to_string_lossy().to_string();
        assert!(matches!(AnswerReview::default().check(bad.clone(), &rl, Some(&root), &[], true), Reviewed::Show(s) if s == bad));
        // Unless this turn is what put it there.
        let mine = vec![folder.join("shared.lua").to_string_lossy().to_string()];
        assert!(matches!(AnswerReview::default().check(bad.clone(), &rl, Some(&root), &mine, true), Reviewed::Correct(_)));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn with_no_reference_data_nothing_is_doubted() {
        let rl = RedLookupEngine::open(":memory:".into()).unwrap();
        assert!(doubtful_natives("`GetVehicleParent` and 0xA945287E6C6F2D63", "", &rl).is_empty());
    }

    /// Run the check over real RedM scripts to see what it would wrongly doubt:
    /// `SCOUT_CHECK_DIR=C:\path\to\resources cargo test doubts_in_real_scripts -- --ignored --nocapture`
    #[test]
    #[ignore = "set SCOUT_CHECK_DIR to a folder of Lua scripts"]
    fn doubts_in_real_scripts() {
        let Ok(dir) = std::env::var("SCOUT_CHECK_DIR") else { return };
        let rl = engine();
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let (mut files, mut flagged_files) = (0usize, 0usize);
        for entry in walkdir::WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
            if entry.path().extension().and_then(|e| e.to_str()) != Some("lua") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            files += 1;
            let doubts = doubtful_natives(&text, "", &rl);
            if !doubts.is_empty() {
                flagged_files += 1;
            }
            for d in doubts {
                *counts.entry(d.written).or_default() += 1;
            }
        }
        let mut list: Vec<(String, usize)> = counts.into_iter().collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        println!("{files} files, {flagged_files} with a doubt, {} distinct names", list.len());
        for (name, n) in list.iter().take(120) {
            println!("{n:5}  {name}");
        }
    }
}
