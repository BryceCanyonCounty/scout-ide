use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::Child,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Selection {
    pub path: PathBuf,
    pub sha256: String,
    pub bytes: u64,
}

fn local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        path.is_absolute()
            && matches!(path.components().next(),
            Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    }
    #[cfg(not(windows))]
    path.is_absolute()
}

impl Selection {
    /// Identify the actual file. A matching digest identifies bytes only, not model quality.
    #[cfg(test)]
    fn inspect(path: PathBuf) -> Result<Self> {
        Self::inspect_with(path, |_, _| Ok(()))
    }

    pub fn inspect_with(
        path: PathBuf,
        mut advance: impl FnMut(u64, u64) -> Result<()>,
    ) -> Result<Self> {
        ensure!(
            local(&path)
                && path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("gguf")),
            "Choose a local GGUF file."
        );
        let resolved = path
            .canonicalize()
            .context("The chosen file is unavailable. Choose it again.")?;
        ensure!(
            local(&resolved) && resolved.is_file(),
            "Choose a regular local model file."
        );
        let mut file = File::open(&resolved)?;
        let meta = file.metadata()?;
        let mut header = [0; 24];
        file.read_exact(&mut header)
            .context("Incomplete GGUF header.")?;
        let version = u32::from_le_bytes(header[4..8].try_into().unwrap());
        let tensors = u64::from_le_bytes(header[8..16].try_into().unwrap());
        let fields = u64::from_le_bytes(header[16..24].try_into().unwrap());
        ensure!(
            &header[..4] == b"GGUF"
                && matches!(version, 2 | 3)
                && tensors > 0
                && fields > 0
                && meta.len() > 24,
            "Expected a GGUF v2 or v3 model with weights."
        );
        let mut hash = Sha256::new();
        hash.update(header);
        let mut buf = vec![0; 1024 * 1024];
        let mut bytes = 24;
        advance(bytes, meta.len())?;
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            bytes += n as u64;
            advance(bytes, meta.len())?;
        }
        let after = file.metadata()?;
        ensure!(
            bytes == meta.len() && after.len() == bytes && meta.modified()? == after.modified()?,
            "The model changed during inspection. Choose it again."
        );
        Ok(Self {
            path,
            sha256: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
            bytes,
        })
    }

    pub fn recheck(&self, advance: impl FnMut(u64, u64) -> Result<()>) -> Result<()> {
        ensure!(
            Self::inspect_with(self.path.clone(), advance)? == *self,
            "The chosen model has changed. Review the file and select it again."
        );
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct LocalProgress {
    pub generation: u64,
    pub done: u64,
    pub total: u64,
    pub launching: bool,
}

#[derive(Default)]
pub(super) struct Runtime {
    pub progress: Option<LocalProgress>,
    pub selection: Option<Selection>,
    pub child: Option<Child>,
    pub key: Option<String>,
    pub loading: bool,
    pub generation: u64,
    pub mode: Option<&'static str>,
    pub launched: Option<Selection>,
}

impl Runtime {
    pub fn begin(&mut self, launching: bool) -> Result<u64> {
        self.stopped()?;
        self.generation = self.generation.wrapping_add(1);
        self.loading = launching;
        self.progress = Some(LocalProgress {
            generation: self.generation,
            launching,
            done: 0,
            total: 0,
        });
        Ok(self.generation)
    }
    pub fn advance(&mut self, generation: u64, done: u64, total: u64) -> Result<()> {
        let current = self
            .progress
            .as_mut()
            .filter(|v| v.generation == generation)
            .context("Local model check cancelled.")?;
        current.done = done;
        current.total = total;
        Ok(())
    }
    pub fn cancel(&mut self, generation: u64) -> bool {
        if !self.progress.is_some_and(|v| v.generation == generation) {
            return false;
        }
        self.stop();
        true
    }
    pub fn stop(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.loading = false;
        self.progress = None;
        self.mode = None;
        self.launched = None;
        self.key = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    pub fn refresh(&mut self) {
        // The starter owns the exit code while it waits for /health.
        if !self.loading
            && self
                .child
                .as_mut()
                .is_some_and(|c| !matches!(c.try_wait(), Ok(None)))
        {
            self.stop();
        }
    }
    pub fn stopped(&mut self) -> Result<u64> {
        self.refresh();
        ensure!(
            self.progress.is_none(),
            "Another local model operation is in progress."
        );
        ensure!(
            !self.loading && self.child.is_none(),
            "Stop the local model before choosing another file."
        );
        Ok(self.generation)
    }
    pub fn finish_check(&mut self, generation: u64) -> Result<()> {
        ensure!(
            self.progress
                .is_some_and(|p| p.generation == generation && !p.launching)
                && !self.loading
                && self.child.is_none(),
            "Local model check cancelled."
        );
        self.progress = None;
        Ok(())
    }
    pub fn select(&mut self, generation: u64, selection: Result<Option<Selection>>) -> Result<()> {
        self.finish_check(generation)?;
        self.selection = selection?;
        Ok(())
    }
    pub fn check_launch(&self, id: u64) -> Result<()> {
        ensure!(
            self.loading && id == self.generation,
            "Local model start was cancelled."
        );
        Ok(())
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(path: &Path, byte: u8) {
        let mut content = b"GGUF".to_vec();
        content.extend(3u32.to_le_bytes());
        content.extend(2u64.to_le_bytes());
        content.extend(1u64.to_le_bytes());
        content.extend([byte; 512]);
        std::fs::write(path, content).unwrap();
    }

    #[test]
    fn model_selection_checks_header_extension_and_bytes_again_at_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("candidate.gguf");
        std::fs::write(&path, b"bad").unwrap();
        assert!(Selection::inspect(path.clone()).is_err());
        std::fs::write(&path, [42; 128]).unwrap();
        assert!(Selection::inspect(path.clone()).is_err());
        fixture(&path, 5);
        let selection = Selection::inspect(path.clone()).unwrap();
        assert_eq!(selection.bytes, 536);
        assert_eq!(
            selection.sha256,
            Sha256::digest(std::fs::read(&path).unwrap())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        selection.recheck(|_, _| Ok(())).unwrap();
        fixture(&path, 8);
        assert!(selection.recheck(|_, _| Ok(())).is_err());
        let text = path.with_extension("txt");
        std::fs::rename(&path, &text).unwrap();
        assert!(Selection::inspect(text).is_err());
        assert!(selection.recheck(|_, _| Ok(())).is_err());
    }

    #[test]
    fn stop_and_new_choices_invalidate_late_starts_and_hash_results() {
        let mut runtime = Runtime::default();
        let initial = runtime.begin(true).unwrap();
        assert!(runtime.select(initial, Ok(None)).is_err());
        runtime.check_launch(initial).unwrap();
        assert!(runtime.begin(false).is_err());
        assert!(runtime.cancel(initial));
        assert!(runtime.check_launch(initial).is_err());
        let id = runtime.begin(false).unwrap();
        assert!(!runtime.cancel(initial));
        assert!(runtime.select(initial, Ok(None)).is_err());
        runtime.advance(id, 42, 84).unwrap();
        assert_eq!(runtime.progress.unwrap().done, 42);
        runtime.select(id, Ok(None)).unwrap();
        assert!(runtime.select(id, Ok(None)).is_err());
        assert!(!runtime.cancel(id));
    }

    #[test]
    fn cancel_while_hashing_discards_only_the_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.gguf");
        let next = dir.path().join("next.gguf");
        fixture(&old, 1);
        fixture(&next, 2);
        let mut runtime = Runtime::default();
        let generation = runtime.begin(false).unwrap();
        let original = Selection::inspect(old).unwrap();
        runtime
            .select(generation, Ok(Some(original.clone())))
            .unwrap();
        let id = runtime.begin(false).unwrap();
        let result = Selection::inspect_with(next, |done, total| {
            if done == total {
                assert!(runtime.cancel(id))
            }
            runtime.advance(id, done, total)
        });
        assert!(result.is_err());
        assert!(runtime.select(id, result.map(Some)).is_err());
        assert_eq!(runtime.selection, Some(original));
        assert!(runtime.progress.is_none());
        let id = runtime.begin(false).unwrap();
        assert!(runtime
            .select(id, Err(anyhow::anyhow!("read failed")))
            .is_err());
        assert!(runtime.progress.is_none() && runtime.selection.is_some());
    }

    #[test]
    fn inspecting_an_installation_never_changes_the_launch_target() -> Result<()> {
        let manager = super::super::SlmManager::new();
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("measured.gguf");
        assert!(manager.inspect_installed_at(&file).is_err());
        assert!(manager.progress().is_none());
        fixture(&file, 3);
        let measured = manager.inspect_installed_at(&file)?;
        assert_eq!(measured, Selection::inspect(file.clone())?);
        assert!(manager.progress().is_none());
        assert!(manager.runtime.lock().unwrap().selection.is_none());
        manager.select_model(Some(file.to_string_lossy().to_string()))?;
        assert!(manager.inspect_installed_at(&file).is_err());
        assert_eq!(
            manager.runtime.lock().unwrap().selection.as_ref(),
            Some(&measured)
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires an explicit test GGUF and an independently recorded digest"]
    fn real_model_checksum() -> Result<()> {
        let path = PathBuf::from(std::env::var("SCOUT_TEST_GGUF")?);
        let expected = std::env::var("SCOUT_TEST_DIGEST")?;
        let mut previous = 0;
        let started = std::time::Instant::now();
        let model = Selection::inspect_with(path, |done, total| {
            ensure!(done > previous && done <= total);
            previous = done;
            Ok(())
        })?;
        ensure!(
            model.bytes == previous && expected == model.sha256,
            "Model digest or size differs"
        );
        let manager = super::super::SlmManager::new();
        if super::super::SlmManager::installed_model_path().as_ref() == Some(&model.path) {
            let measured = manager.inspect_installed_model()?;
            ensure!(!measured.custom && measured.model_sha256 == Some(model.sha256.clone()));
            ensure!(measured.model_bytes == Some(previous) && manager.progress().is_none());
            ensure!(manager.status().model_sha256.is_none());
            println!("Verified the installed file, with no model selection change.");
        }
        println!(
            "Checked {} bytes in {:.2}s",
            previous,
            started.elapsed().as_secs_f64()
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires an explicit local GGUF, llama-server, disposable profile and free model port"]
    fn local_session_model_lifecycle() -> Result<()> {
        use super::super::SlmManager;
        let file = std::env::var("SCOUT_TEST_GGUF")?;
        let profile =
            PathBuf::from(std::env::var_os("SCOUT_TEST_HOME").context("Set a temporary profile")?);
        ensure!(
            profile.is_dir()
                && crate::app_data_root() == profile.join("profile")
                && !crate::app_data_root().exists(),
            "Use a new empty scout-e2e-* folder under the temp directory."
        );
        let manager = SlmManager::new();
        let original = manager.find_model_path();
        let chosen = manager.select_model(Some(file))?;
        ensure!(
            chosen.custom && chosen.model_present && chosen.llama_server_present && !chosen.running
        );
        let active = manager.start_local_slm(None)?;
        ensure!(active.running && !active.loading && active.model_sha256 == chosen.model_sha256);
        ensure!(manager.select_model(None).is_err());
        ensure!(manager.install_local(super::super::InstallAction::Missing, &|_| {}).is_err());
        let answer: serde_json::Value = ureq::AgentBuilder::new().redirects(0).build().post(&format!("{}/chat/completions", active.endpoint.trim_end_matches('/')))
            .set("Authorization", &format!("Bearer {}", manager.session_key()?))
            .timeout(std::time::Duration::from_secs(45))
            .send_json(serde_json::json!({
                "model": active.model_alias, "temperature": 0, "max_tokens": 48,
                "chat_template_kwargs": {"enable_thinking": false},
                "messages": [{"role":"user","content":"What does this Lua script print? print(41 + 1) Reply with only the number."}]
            }))?.into_json()?;
        let reply = answer["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .trim();
        ensure!(
            reply.contains("42"),
            "Expected the Lua output in the model response."
        );
        println!(
            "Session model {} on {} ({}) answered the Lua check.",
            chosen.model_sha256.as_deref().unwrap(),
            active.model_alias,
            active.execution_mode
        );
        let stopped = manager.stop_local_slm();
        ensure!(stopped.custom && !stopped.running && stopped.execution_mode == "standby");
        let reset = manager.select_model(None)?;
        ensure!(!reset.custom && reset.model_sha256.is_none() && !reset.running);
        ensure!(
            manager.find_model_path() == original,
            "Installed model changed."
        );
        Ok(())
    }

    #[test]
    fn losing_a_session_model_never_silently_selects_the_installed_model() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scout-1-q4_k_m.gguf");
        fixture(&path, 1);
        let manager = super::super::SlmManager::new();
        let chose = manager
            .select_model(Some(path.to_string_lossy().into_owned()))
            .unwrap();
        assert!(chose.custom && !chose.running && chose.model_sha256.is_some());
        assert_eq!(chose.model_tier, "Scout Custom");
        std::fs::remove_file(path).unwrap();
        assert!(manager.find_model_path().is_none());
        assert!(!manager.status().model_present);
        assert!(!manager.select_model(None).unwrap().custom);
    }
}
