//! Finds the natives a request written in plain words is about.
//!
//! "How do I spawn a horse the player can ride?" names no native, yet it is about
//! `CREATE_PED` and `SET_PED_ONTO_MOUNT`. A native is picked by three things:
//!
//! 1. Its name holds words of the request, or what scripters mean by them (`spawn` is
//!    `CREATE`, `noon` is `CLOCK`). A word few natives have says more than one many have,
//!    and a word the request keeps repeating says more than one it says once.
//! 2. Little of its name is about something else (`SET_TRAIN_SPEED` beats a ten-word name
//!    that happens to hold `TRAIN`).
//! 3. Real scripts use it. `native_usage.tsv` counts the scripts that call each native
//!    (rebuild it with `pipeline/build_native_usage.py` in scout-model-training).
//!
//! Then, for each thing the request names, the natives scripts reach for most are added even
//! when their names say little: a request about a "prompt" gets `_UI_PROMPT_REGISTER_BEGIN`
//! and `_UI_PROMPT_SET_ENABLED`, which every prompt needs and no request ever words.

use super::REQUEST_STOP_WORDS;
use once_cell::sync::Lazy;
use std::collections::HashMap;

static USAGE: Lazy<HashMap<&'static str, u32>> = Lazy::new(|| {
    include_str!("native_usage.tsv")
        .lines()
        .filter_map(|line| {
            let (name, count) = line.split_once('\t')?;
            Some((name, count.trim().parse().ok()?))
        })
        .collect()
});

/// How many real scripts use the native with this name.
pub fn scripts_using(name: &str) -> u32 {
    USAGE.get(name).copied().unwrap_or(0)
}

/// A word few enough natives have to say what a request is about.
const SAYS_SOMETHING: usize = 200;
/// The most words of one request that are looked up.
const MAX_TERMS: usize = 32;
/// A native has to score this share of the best one to be worth showing.
const WORTH_SHOWING: f64 = 0.25;
/// How many of the most used natives are added for each thing the request names.
const STAPLES_PER_WORD: usize = 3;
/// A native this many scripts use is one scripters reach for.
const STAPLE_SCRIPTS: u32 = 5;

/// Several words that mean one thing, replaced before the words are read.
const PHRASES: &[(&str, &str)] = &[
    ("time of day", "clock"),
    ("god mode", "invincible"),
    ("re-attach", "attach"),
    ("reattach", "attach"),
];

/// What scripters mean by a word: the words on the left, in a request, point at natives with
/// one of the words on the right in their name.
const CONCEPTS: &[(&[&str], &[&str])] = &[
    (&["spawn", "summon"], &["CREATE"]),
    (&["despawn"], &["DELETE"]),
    (&["horse", "mount", "ride", "rideable", "riding"], &["MOUNT", "HORSE"]),
    (&["horse", "npc", "animal", "character"], &["PED"]),
    (&["clock", "noon", "midnight", "hour", "daytime", "night", "morning"], &["CLOCK"]),
    (&["freeze", "frozen"], &["PAUSE", "FREEZE"]),
    (&["rain", "raining", "snow", "fog", "storm", "sunny", "thunder"], &["WEATHER"]),
    (&["godmode", "invulnerable", "immortal"], &["INVINCIBLE"]),
    (&["gun", "revolver", "rifle", "pistol", "shotgun", "repeater", "knife"], &["WEAPON"]),
    (&["bullet", "ammunition"], &["AMMO"]),
    (&["wagon", "cart", "coach", "stagecoach"], &["DRAFT", "VEHICLE"]),
    (&["carriage", "wagon", "cart"], &["CARRIAGE", "WAGON"]),
    (&["attach", "detach", "couple", "uncouple"], &["ATTACH", "DETACH"]),
    (&["coordinates", "position", "location", "pos"], &["COORDS"]),
    (&["direction", "facing"], &["HEADING"]),
    (&["teleport", "warp"], &["COORDS", "TELEPORT"]),
    (&["marker"], &["BLIP"]),
    (&["key", "button", "keybind", "press", "pressed"], &["CONTROL", "PRESSED"]),
    (&["animation", "emote"], &["ANIM"]),
    (&["heal", "hp"], &["HEALTH"]),
    (&["revive", "respawn"], &["RESURRECT", "REVIVE"]),
    (&["camera", "cutscene"], &["CAM"]),
    (&["audio", "music"], &["SOUND", "AUDIO", "MUSIC"]),
    (&["prop"], &["OBJECT"]),
    (&["lock", "locked", "unlock"], &["DOOR"]),
    (&["burn", "flame"], &["FIRE"]),
    (&["explode"], &["EXPLOSION"]),
    (&["clothes", "clothing"], &["OUTFIT", "COMPONENT"]),
    (&["invisible", "hide", "hidden"], &["VISIBLE", "ALPHA"]),
    (&["die", "died", "dead", "kill", "killed"], &["DEAD", "DEATH"]),
    (&["synced", "sync", "networked"], &["NETWORK"]),
    (&["passenger", "driver"], &["SEAT"]),
    (&["canoe", "ship"], &["BOAT"]),
    (&["effect", "particle", "smoke"], &["PTFX", "PARTICLE"]),
    (&["tie", "tied", "handcuff", "cuff"], &["HOGTIE"]),
];

/// Words that are as much plain talk as they are native words ("give me an example", "next
/// to the player"). They count for a native that something else already points at, and never
/// bring one in by themselves.
const SAID_IN_PASSING: &[&str] = &[
    "add", "all", "call", "can", "change", "check", "clear", "close", "create", "find", "front", "get", "give",
    "has", "make", "move", "moving", "name", "near", "new", "next", "open", "play", "print", "run", "server",
    "set", "show", "start", "stop", "time", "type",
];

/// Three-letter words that say nothing about what the user wants.
const SHORT_FILLER: &[&str] = &[
    "and", "any", "are", "but", "did", "for", "got", "had", "her", "him", "his", "how", "its", "let", "lua",
    "may", "not", "now", "off", "one", "our", "out", "own", "per", "say", "see", "she", "the", "too", "try",
    "two", "use", "via", "was", "way", "who", "why", "yet", "you",
];

/// One word of a request, with the words of native names it points at.
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub word: String,
    /// Name words in capitals, each with how much a match is worth (1.0 for the word itself,
    /// less for what it only implies).
    pub looks_for: Vec<(String, f64)>,
    /// How many times the request says the word.
    pub times: usize,
    /// See `SAID_IN_PASSING`.
    pub in_passing: bool,
}

/// A word and its plain forms, in capitals: "trains" also looks for TRAIN, "moving" for MOV.
pub fn word_stems(word: &str) -> Vec<String> {
    let w = word.to_ascii_uppercase();
    let mut out = vec![w.clone()];
    for ending in ["ING", "ED", "ES", "S"] {
        if let Some(stem) = w.strip_suffix(ending) {
            if stem.len() >= 3 && !out.iter().any(|s| s == stem) {
                out.push(stem.to_string());
            }
        }
    }
    out
}

/// True when a word of a native's name is `stem`, give or take an ending: `TRAIN` matches the
/// `TRAIN` of `SET_TRAIN_SPEED` and the `TRAINS` of `DELETE_ALL_TRAINS`, not `CONSTRAINED`,
/// and `PRESS` does not match `PRESENT`, nor `REVOLV` (from "revolves") `REVOLVER`.
pub fn is_word(name_word: &str, stem: &str) -> bool {
    name_word
        .strip_prefix(stem)
        .is_some_and(|ending| matches!(ending, "" | "S" | "ES" | "ED" | "D" | "E" | "ING"))
}

/// The words of a request worth looking up, in the order they first appear.
pub fn request_terms(text: &str) -> Vec<Term> {
    let mut lower = text.to_ascii_lowercase();
    for (phrase, word) in PHRASES {
        lower = lower.replace(phrase, word);
    }
    let mut terms: Vec<Term> = Vec::new();
    for word in lower.split(|c: char| !c.is_ascii_alphabetic()) {
        if word.len() < 3 || SHORT_FILLER.contains(&word) {
            continue;
        }
        let in_passing = SAID_IN_PASSING.contains(&word);
        if !in_passing && REQUEST_STOP_WORDS.contains(&word) {
            continue;
        }
        if let Some(known) = terms.iter_mut().find(|t| t.word == word) {
            known.times += 1;
            continue;
        }
        if terms.len() >= MAX_TERMS {
            continue;
        }
        let stems = word_stems(word);
        let mut looks_for: Vec<(String, f64)> = stems.iter().map(|s| (s.clone(), 1.0)).collect();
        for (said, meant) in CONCEPTS {
            if said.iter().any(|s| stems.iter().any(|stem| stem.eq_ignore_ascii_case(s))) {
                for name_word in *meant {
                    if !looks_for.iter().any(|(known, _)| known == name_word) {
                        looks_for.push((name_word.to_string(), 0.8));
                    }
                }
            }
        }
        terms.push(Term { word: word.to_string(), looks_for, times: 1, in_passing });
    }
    terms
}

/// The natives `terms` are about, best first: indexes into `names`, at most `limit`.
pub fn rank(names: &[String], terms: &[Term], limit: usize) -> Vec<usize> {
    if names.is_empty() || terms.is_empty() {
        return Vec::new();
    }
    let name_words: Vec<Vec<&str>> = names.iter().map(|n| n.split('_').filter(|w| !w.is_empty()).collect()).collect();
    let total = names.len() as f64;

    struct Standing {
        /// What each word of the name is worth, by its place in the name. Two words of the
        /// request that point at the same name word ("horse" and "ride" at `MOUNT`) count once.
        worth: Vec<f64>,
        /// A word that says something points at it.
        wanted: bool,
    }
    let mut standing: HashMap<usize, Standing> = HashMap::new();
    let mut staples: Vec<Vec<usize>> = Vec::new();
    for term in terms {
        // What a request keeps coming back to is what it is about.
        let times = term.times.min(3) as f64;
        for (stem, weight) in &term.looks_for {
            let hits: Vec<(usize, usize)> = name_words
                .iter()
                .enumerate()
                .filter_map(|(at, words)| words.iter().position(|w| is_word(w, stem)).map(|place| (at, place)))
                .collect();
            if hits.is_empty() {
                continue;
            }
            let rare = (1.0 + total / hits.len() as f64).ln();
            let says_something = !term.in_passing && hits.len() <= SAYS_SOMETHING;
            if says_something {
                let mut most_used: Vec<(u32, usize)> = hits
                    .iter()
                    .map(|(at, _)| (scripts_using(&names[*at]), *at))
                    .filter(|(scripts, _)| *scripts >= STAPLE_SCRIPTS)
                    .collect();
                most_used.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                most_used.dedup_by(|later, first| names[later.1] == names[first.1]);
                staples.push(most_used.into_iter().take(STAPLES_PER_WORD).map(|(_, at)| at).collect());
            }
            for (at, place) in hits {
                let s = standing
                    .entry(at)
                    .or_insert_with(|| Standing { worth: vec![0.0; name_words[at].len()], wanted: false });
                s.worth[place] = s.worth[place].max(weight * rare * times);
                s.wanted |= says_something;
            }
        }
    }

    let mut ranked: Vec<(f64, usize)> = standing
        .into_iter()
        .filter(|(_, s)| s.wanted)
        .map(|(at, s)| {
            let about_something_else = s.worth.iter().filter(|w| **w == 0.0).count() as f64;
            let used = (1.0 + scripts_using(&names[at]) as f64).ln();
            (s.worth.iter().sum::<f64>() / (1.0 + 0.1 * about_something_else) * (0.6 + 0.25 * used), at)
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(names[a.1].len().cmp(&names[b.1].len()))
            .then(a.1.cmp(&b.1))
    });
    let best = ranked.first().map(|r| r.0).unwrap_or(0.0);
    let limit = limit.max(1);
    let by_score: Vec<usize> =
        ranked.into_iter().take_while(|(score, _)| *score >= best * WORTH_SHOWING).map(|(_, at)| at).collect();
    if by_score.is_empty() {
        return Vec::new();
    }

    // The most used natives for each word, a round at a time so every word gets its turn, in
    // up to half the places.
    let mut staple: Vec<usize> = Vec::new();
    for round in 0..STAPLES_PER_WORD {
        for group in &staples {
            if let Some(at) = group.get(round) {
                if staple.len() < limit / 2 && !staple.iter().any(|known| names[*known] == names[*at]) {
                    staple.push(*at);
                }
            }
        }
    }
    let leading = limit.min(by_score.len());
    let extra: Vec<usize> = staple.into_iter().filter(|at| !by_score[..leading].contains(at)).collect();
    let mut out: Vec<usize> = by_score.into_iter().take(limit - extra.len().min(limit - 1)).collect();
    for at in extra {
        if out.len() < limit && !out.contains(&at) {
            out.push(at);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filler_is_dropped_and_repeats_are_counted() {
        let terms = request_terms("How do I resolve the train cart issue? The TRAIN is stuck.");
        let words: Vec<(&str, usize)> = terms.iter().map(|t| (t.word.as_str(), t.times)).collect();
        assert_eq!(words, vec![("train", 2), ("cart", 1)]);
        // "cart" is also what scripters call a wagon or a train carriage.
        let cart: Vec<&str> = terms[1].looks_for.iter().map(|(w, _)| w.as_str()).collect();
        assert_eq!(cart, vec!["CART", "DRAFT", "VEHICLE", "CARRIAGE", "WAGON"]);
        assert!(request_terms("thanks, that works now").is_empty());
    }

    #[test]
    fn words_match_whole_name_words() {
        assert_eq!(word_stems("trains"), vec!["TRAINS".to_string(), "TRAIN".to_string()]);
        assert_eq!(word_stems("teleporting"), vec!["TELEPORTING".to_string(), "TELEPORT".to_string()]);
        assert_eq!(word_stems("peds"), vec!["PEDS".to_string(), "PED".to_string()]);
        assert!(is_word("TRAIN", "TRAIN") && is_word("TRAINS", "TRAIN") && is_word("MOVE", "MOV"));
        assert!(!is_word("CONSTRAINED", "TRAIN") && !is_word("PRESENT", "PRESS") && !is_word("FRONTEND", "FRONT"));
        assert!(!is_word("REVOLVER", "REVOLV"));
    }

    #[test]
    fn phrases_and_passing_words_are_read_as_meant() {
        let terms = request_terms("Freeze the time of day; give me the time.");
        let clock = terms.iter().find(|t| t.word == "clock").expect("time of day is the clock");
        assert!(!clock.in_passing);
        assert!(terms.iter().find(|t| t.word == "give").is_some_and(|t| t.in_passing));
        assert!(terms.iter().find(|t| t.word == "time").is_some_and(|t| t.in_passing && t.times == 1));
    }

    #[test]
    fn a_word_said_in_passing_brings_nothing_in_alone() {
        let names: Vec<String> = ["GIVE_WEAPON_TO_PED", "SET_PED_NAME", "GET_TRAIN_CARRIAGE", "SET_TRAIN_SPEED"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(rank(&names, &request_terms("give me a name for it"), 10).is_empty());
        // With a word that says something, the passing word helps pick between natives.
        let picked = rank(&names, &request_terms("give the player a revolver"), 10);
        assert_eq!(picked, vec![0]);
        let picked = rank(&names, &request_terms("set the speed of my train"), 10);
        assert_eq!(picked.first(), Some(&3));
    }

    #[test]
    fn what_scripts_use_most_is_added_for_each_word() {
        // Both are real natives with these usage counts in the table; only one name says "pressed".
        let names: Vec<String> = ["_UI_PROMPT_IS_JUST_PRESSED", "_UI_PROMPT_REGISTER_BEGIN", "IS_CONTROL_JUST_PRESSED"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(scripts_using("_UI_PROMPT_REGISTER_BEGIN") >= STAPLE_SCRIPTS);
        let picked = rank(&names, &request_terms("a prompt that is pressed, pressed, pressed"), 2);
        assert_eq!(picked.len(), 2);
        assert!(picked.contains(&1), "the native every prompt needs is in: {picked:?}");
    }

    #[test]
    fn the_usage_table_is_read() {
        assert!(scripts_using("GET_ENTITY_COORDS") > 100);
        assert_eq!(scripts_using("NOT_A_NATIVE"), 0);
    }
}
