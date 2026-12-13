//! A private overlay for one turn. Never publish partial changes on cancellation.
use super::{
    checkpoints::FileEdit,
    paths::{resolve_in_workspace, Access},
};
use serde_json::{json, Value};
use std::{path::Path, sync::Mutex};

#[derive(Default)]
pub struct Proposal(Mutex<Vec<FileEdit>>);

impl Proposal {
    pub fn stage(&self, path: &str, expected: Option<String>, content: &str) {
        let mut edits = self.0.lock().unwrap();
        if let Some(edit) = edits.iter_mut().find(|e| e.path == path) {
            edit.content = content.into();
        } else {
            edits.push(FileEdit {
                path: path.into(),
                expected,
                content: content.into(),
            });
        }
    }
    pub fn get(&self, path: &Path) -> Option<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find(|e| Path::new(&e.path) == path)
            .map(|e| e.content.clone())
    }
    pub fn pending(&self) -> bool {
        self.0
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.expected.as_ref() != Some(&e.content))
    }
    pub fn paths(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.expected.as_ref() != Some(&e.content))
            .map(|e| e.path.clone())
            .collect()
    }
    pub fn finish(self) -> Vec<FileEdit> {
        self.0
            .into_inner()
            .unwrap()
            .into_iter()
            .filter(|e| e.expected.as_ref() != Some(&e.content))
            .collect()
    }
    /// Only summarize concrete contents of the **final** proposal. Earlier
    /// revisions, model descriptions and intermediate checks can disagree.
    pub(super) fn describe(&self, response: &mut super::AgentTurnResponse) {
        let edits = self.0.lock().unwrap();
        let pending = edits
            .iter()
            .filter(|e| e.expected.as_ref() != Some(&e.content))
            .collect::<Vec<_>>();
        if pending.is_empty() {
            return;
        }
        let mut report = match pending.len() {
            1 => "One proposed file is pending review.".to_string(),
            n => format!("{n} proposed files are pending review."),
        };
        report.push_str(" No files have been saved by this proposal.\n");
        for edit in pending.iter().take(8) {
            report.push_str("\n- ");
            report.push_str(&file_change(edit));
        }
        if pending.len() > 8 {
            report.push_str(&format!("\n- {} more in the review.", pending.len() - 8));
        }
        let failed = response
            .traces
            .iter()
            .filter(|t| !t.ok && matches!(t.tool.as_str(), "edit_file" | "write_file"))
            .count();
        if failed > 0 {
            report.push_str("\n\nSome editing attempts failed. Check that the final proposal includes everything you requested.");
        }
        let observed = response
            .traces
            .iter()
            .any(|t| t.ok && t.tool == "check_action" && t.observation.is_some());
        if observed {
            report.push_str("\n\nThe simulator recorded an action during this turn. Recheck the selected changes against the expected result.");
        } else {
            report.push_str("\n\nNo successful action check was recorded for this turn.");
        }
        report.push_str(" Gameplay is unverified.");
        let notes = std::mem::replace(&mut response.reply, report);
        response.model_notes = (!notes.trim().is_empty()).then_some(notes);
    }
    pub fn validate(root: &str, edits: &[FileEdit]) -> Result<(), String> {
        for edit in edits {
            resolve_in_workspace(Some(root), &edit.path, Access::Write)?;
        }
        Ok(())
    }
}

// Describe location and very small literal changes only. Never echo entire
// source lines, strings, absolute paths, or inferred behavior into history.
fn file_change(edit: &FileEdit) -> String {
    let label = super::file_label(&edit.path)
        .chars()
        .take(96)
        .map(|c| {
            if c.is_control() || matches!(c, '`' | '<' | '>') {
                '_'
            } else {
                c
            }
        })
        .collect::<String>();
    let Some(old) = edit.expected.as_ref() else {
        return format!("`{label}` · new file");
    };
    let mut before = old.split_inclusive('\n');
    let mut after = edit.content.split_inclusive('\n');
    let mut number = 1;
    loop {
        let (a, b) = (before.next(), after.next());
        if a == b && a.is_some() {
            number += 1;
            continue;
        }
        let location = format!("`{label}` · first difference on line {number}");
        if let (Some(a), Some(b)) = (a, b) {
            if label.to_ascii_lowercase().ends_with(".lua")
                && a.len() < 2048
                && b.len() < 2048
                && before.eq(after)
            {
                if let Some(text) = literal_change(a, b) {
                    return format!("`{label}` · line {number} · {text}");
                }
            }
        }
        return location;
    }
}

fn literal_change(old: &str, new: &str) -> Option<String> {
    use regex::Regex;
    use std::sync::LazyLock;
    static VALUE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(price|cost|tax|stock|amount|quantity|count|rate|radius|limit|fee)\s*=\s*(-?\d{1,7}(?:\.\d{1,4})?)\b").unwrap()
    });
    if old.contains(['\'', '"']) || old.contains("--") || new.contains("--") {
        return None;
    }
    for captures in VALUE.captures_iter(old) {
        let value = captures.get(2)?;
        let Some(changed) = new
            .strip_prefix(&old[..value.start()])
            .and_then(|s| s.strip_suffix(&old[value.end()..]))
        else {
            continue;
        };
        if changed == value.as_str()
            || changed.len() > 12
            || !changed
                .chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
            || changed.parse::<f64>().is_err()
        {
            continue;
        }
        return Some(format!(
            "`{}` from `{}` to `{changed}`",
            &captures[1],
            value.as_str()
        ));
    }
    for (from, to) in [(">", ">="), ("<", "<="), (">=", ">"), ("<=", "<")] {
        if old.matches(from).count() == 1 && old.replacen(from, to, 1) == new {
            return Some(format!("comparison from `{from}` to `{to}`"));
        }
    }
    None
}

pub fn result(path: &str, report: Value) -> (String, bool, String) {
    let ok = report["checked"] != true || report["passed"] == true;
    (
        json!({"ok":ok,"saved":false,"proposed":true,"path":path,"auto_verify":report}).to_string(),
        ok,
        if ok {
            format!("Proposed {path} for review")
        } else {
            format!("Checks failed for the proposal in {path}")
        },
    )
}

#[test]
fn repeated_edits_preserve_original_and_cancel_noops() {
    let set = Proposal::default();
    set.stage("a", None, "first");
    set.stage("a", Some("first".into()), "last");
    set.stage("b", Some("original".into()), "other");
    set.stage("b", None, "original");
    assert_eq!(set.get(Path::new("a")).unwrap(), "last");
    assert_eq!(set.paths(), vec!["a"]);
    let edits = set.finish();
    assert_eq!(edits.len(), 1);
    assert!(edits[0].expected.is_none());
}
