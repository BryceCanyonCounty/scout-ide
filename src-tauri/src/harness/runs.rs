//! Who is running Scout right now, and what each run is waiting for.
//!
//! Every run (the chat panel, the inline edit bar, the release notes writer) gets its own id
//! and its own Stop flag, so stopping one never stops another. Only one chat-panel run may be
//! going at a time.
//!
//! Some steps need the user's OK first (reloading a resource on the server, changing the files
//! that tell Scout how to behave). The run asks here and waits until the user answers in the
//! panel, or presses Stop.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct RunsInner {
    runs: HashMap<String, Arc<AtomicBool>>,
    panel: Option<String>,
}

#[derive(Default)]
pub struct AgentRuns {
    inner: Mutex<RunsInner>,
    seq: AtomicU64,
}

impl AgentRuns {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a run. `wanted_id` is the id the caller picked (so it can stop the run and
    /// recognise its progress events); one is made up when it is missing.
    pub fn start(&self, wanted_id: Option<&str>, panel: bool) -> Result<(String, Arc<AtomicBool>), String> {
        let mut inner = self.inner.lock().unwrap();
        if panel && inner.panel.as_ref().is_some_and(|id| inner.runs.contains_key(id)) {
            return Err("Scout is already working on a message. Wait for it to finish, or press Stop.".into());
        }
        let id = match wanted_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) if inner.runs.contains_key(id) => {
                return Err("Could not start Scout: a run with this id is already going.".into())
            }
            Some(id) => id.to_string(),
            None => format!("run-{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1),
        };
        let flag = Arc::new(AtomicBool::new(false));
        inner.runs.insert(id.clone(), flag.clone());
        if panel {
            inner.panel = Some(id.clone());
        }
        Ok((id, flag))
    }

    /// The run ended (finished, failed or stopped).
    pub fn finish(&self, id: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.runs.remove(id);
        if inner.panel.as_deref() == Some(id) {
            inner.panel = None;
        }
    }

    /// Stop one run: the one named, or the chat panel's when no id is given.
    /// Returns false when there was nothing to stop.
    pub fn stop(&self, id: Option<&str>) -> bool {
        let inner = self.inner.lock().unwrap();
        let target = match id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => Some(id.to_string()),
            None => inner.panel.clone(),
        };
        match target.and_then(|t| inner.runs.get(&t).cloned()) {
            Some(flag) => {
                flag.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    /// The app is closing: stop everything.
    pub fn stop_all(&self) {
        for flag in self.inner.lock().unwrap().runs.values() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.inner.lock().unwrap().runs.contains_key(id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    Allowed,
    Denied,
    /// The user pressed Stop while the question was open.
    Stopped,
}

/// Questions waiting for the user's Allow or Deny.
#[derive(Default)]
pub struct ApprovalBroker {
    pending: Mutex<HashMap<String, Sender<bool>>>,
    seq: AtomicU64,
}

impl ApprovalBroker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ask, and wait for the answer. `show` receives the question's id and must put the
    /// question in front of the user. Stop (`cancel`) ends the wait at once.
    pub fn ask(&self, cancel: &AtomicBool, show: impl FnOnce(&str)) -> Approval {
        let id = format!("ask-{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1);
        let (tx, rx) = channel();
        self.pending.lock().unwrap().insert(id.clone(), tx);
        show(&id);
        let outcome = loop {
            if cancel.load(Ordering::Relaxed) {
                break Approval::Stopped;
            }
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(true) => break Approval::Allowed,
                Ok(false) => break Approval::Denied,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break Approval::Denied,
            }
        };
        self.pending.lock().unwrap().remove(&id);
        outcome
    }

    /// The user's answer. False when the question is no longer open.
    pub fn answer(&self, id: &str, allow: bool) -> bool {
        match self.pending.lock().unwrap().remove(id) {
            Some(tx) => tx.send(allow).is_ok(),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_run_has_its_own_stop() {
        let runs = AgentRuns::new();
        let (panel_id, panel_flag) = runs.start(Some("panel-1"), true).unwrap();
        let (inline_id, inline_flag) = runs.start(None, false).unwrap();
        assert_ne!(panel_id, inline_id);

        // Stop with no id stops the panel's run only.
        assert!(runs.stop(None));
        assert!(panel_flag.load(Ordering::Relaxed));
        assert!(!inline_flag.load(Ordering::Relaxed));

        assert!(runs.stop(Some(&inline_id)));
        assert!(inline_flag.load(Ordering::Relaxed));
        assert!(!runs.stop(Some("nope")));
    }

    #[test]
    fn a_second_panel_run_is_refused_while_one_is_going() {
        let runs = AgentRuns::new();
        let (first, _) = runs.start(Some("p1"), true).unwrap();
        assert!(runs.start(Some("p2"), true).is_err());
        // Other callers may still run alongside it.
        assert!(runs.start(Some("inline-1"), false).is_ok());
        runs.finish(&first);
        assert!(!runs.is_running(&first));
        assert!(runs.start(Some("p2"), true).is_ok());
        // Stop with no id and no panel run does nothing.
        let empty = AgentRuns::new();
        assert!(!empty.stop(None));
    }

    #[test]
    fn a_run_id_cannot_be_used_twice_at_once() {
        let runs = AgentRuns::new();
        runs.start(Some("x"), false).unwrap();
        assert!(runs.start(Some("x"), false).is_err());
    }

    #[test]
    fn stop_all_stops_every_run() {
        let runs = AgentRuns::new();
        let (_, a) = runs.start(None, true).unwrap();
        let (_, b) = runs.start(None, false).unwrap();
        runs.stop_all();
        assert!(a.load(Ordering::Relaxed) && b.load(Ordering::Relaxed));
    }

    fn ask_and_answer(allow: Option<bool>, stop: bool) -> (Approval, bool) {
        let broker = Arc::new(ApprovalBroker::new());
        let cancel = Arc::new(AtomicBool::new(false));
        let (id_tx, id_rx) = channel::<String>();
        let b2 = broker.clone();
        let c2 = cancel.clone();
        let answerer = std::thread::spawn(move || {
            let id = id_rx.recv().unwrap();
            if stop {
                c2.store(true, Ordering::Relaxed);
                return false;
            }
            b2.answer(&id, allow.unwrap())
        });
        let outcome = broker.ask(&cancel, |id| id_tx.send(id.to_string()).unwrap());
        let answered = answerer.join().unwrap();
        (outcome, answered)
    }

    #[test]
    fn allow_and_deny_reach_the_waiting_run() {
        assert_eq!(ask_and_answer(Some(true), false), (Approval::Allowed, true));
        assert_eq!(ask_and_answer(Some(false), false), (Approval::Denied, true));
    }

    #[test]
    fn stop_ends_the_wait() {
        let started = std::time::Instant::now();
        assert_eq!(ask_and_answer(None, true).0, Approval::Stopped);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn answering_a_question_that_is_gone_does_nothing() {
        let broker = ApprovalBroker::new();
        assert!(!broker.answer("ask-99", true));
        let cancel = AtomicBool::new(true);
        let mut asked = None;
        assert_eq!(broker.ask(&cancel, |id| asked = Some(id.to_string())), Approval::Stopped);
        assert!(!broker.answer(&asked.unwrap(), true), "the question closed with the run");
    }
}
