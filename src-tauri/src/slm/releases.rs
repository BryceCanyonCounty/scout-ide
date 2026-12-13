//! Side-by-side local model upgrades. Only an atomic choice file changes on
//! activation. No path from the file is ever used for discovery or execution.
use super::{
    install::{self, InstallProgress, RELEASE},
    Selection,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InstallAction {
    #[default]
    Missing,
    StudioV5,
    Previous,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Fingerprint {
    bytes: u64,
    sha256: String,
}

impl From<&Selection> for Fingerprint {
    fn from(selection: &Selection) -> Self {
        Self {
            bytes: selection.bytes,
            sha256: selection.sha256.clone(),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Choice {
    studio_v5: bool,
    previous: Option<Fingerprint>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReleaseState {
    pub studio_active: bool,
    pub studio_cached: bool,
    pub can_revert: bool,
    pub issue: Option<String>,
}

pub(super) struct Library {
    dir: PathBuf,
    original: Option<PathBuf>,
}

impl Library {
    pub fn new(original: Option<PathBuf>) -> Self {
        Self {
            dir: install::models_dir(),
            original,
        }
    }

    pub fn studio(&self) -> PathBuf {
        self.dir.join("studio-v5").join(&RELEASE.model.name)
    }

    fn marker(&self) -> PathBuf {
        self.dir.join("active-model.json")
    }

    fn read(&self) -> Result<Choice> {
        let marker = self.marker();
        if !marker.try_exists()? {
            return Ok(Choice::default());
        }
        ensure!(
            fs::metadata(&marker)?.len() <= 4096 && !marker.is_symlink(),
            "The saved model choice is invalid. Move active-model.json aside and choose again."
        );
        serde_json::from_slice(&fs::read(marker)?)
            .context("Cannot read the model choice. Move active-model.json aside and choose again.")
    }

    pub fn state(&self) -> ReleaseState {
        match self.read() {
            Ok(c) => ReleaseState {
                studio_active: c.studio_v5,
                studio_cached: self.studio().is_file(),
                can_revert: c.studio_v5 && c.previous.is_some() && self.original.is_some(),
                issue: None,
            },
            Err(err) => ReleaseState {
                issue: Some(err.to_string()),
                ..Default::default()
            },
        }
    }

    pub fn selected(&self) -> Result<Option<PathBuf>> {
        Ok(if self.read()?.studio_v5 {
            Some(self.studio())
        } else {
            self.original.clone()
        })
    }

    fn save(&self, choice: &Choice, cancel: &AtomicBool) -> Result<()> {
        fs::create_dir_all(&self.dir)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        serde_json::to_writer(&mut file, choice)?;
        file.as_file().sync_all()?;
        ensure!(!cancel.load(Ordering::SeqCst), "Install cancelled.");
        file.persist(self.marker())
            .context("Could not save the model choice. The last choice is unchanged.")?;
        Ok(())
    }

    fn expected_studio() -> Fingerprint {
        Fingerprint {
            bytes: RELEASE.model.size,
            sha256: RELEASE.model.sha256.clone(),
        }
    }

    // Check the selected file again immediately before starting the server.
    // A missing or changed version must never silently select another file.
    pub fn for_launch(&self, advance: impl FnMut(u64, u64) -> Result<()>) -> Result<Selection> {
        let choice = self.read()?;
        let path = if choice.studio_v5 {
            self.studio()
        } else {
            self.original
                .clone()
                .context("Install the local model in Settings under Models.")?
        };
        let checked = Selection::inspect_with(std::path::absolute(path)?, advance)?;
        let expected = if choice.studio_v5 {
            Some(Self::expected_studio())
        } else {
            choice.previous
        };
        ensure!(
            expected.is_none_or(|expected| expected == Fingerprint::from(&checked)),
            "The installed model has changed. Check its file in Settings before using it."
        );
        Ok(checked)
    }

    pub fn switch(
        &self,
        action: InstallAction,
        cancel: &AtomicBool,
        progress: &dyn Fn(InstallProgress),
    ) -> Result<()> {
        let mut choice = self.read()?;
        let inspect = |p: &Path| -> Result<Fingerprint> {
            let mut last = std::time::Instant::now();
            let previous = Selection::inspect_with(std::path::absolute(p)?, |received, total| {
                ensure!(!cancel.load(Ordering::SeqCst), "Install cancelled.");
                if received == total || last.elapsed() >= std::time::Duration::from_millis(200) {
                    last = std::time::Instant::now();
                    progress(InstallProgress {
                        part: "model".into(),
                        phase: "verifying".into(),
                        received,
                        total,
                    });
                }
                Ok(())
            })?;
            Ok(Fingerprint::from(&previous))
        };
        if action == InstallAction::Previous {
            let expected = choice
                .previous
                .as_ref()
                .context("There is no previous model to restore.")?;
            ensure!(choice.studio_v5, "Already using the previous model.");
            let path = self
                .original
                .as_deref()
                .context("The previous file is missing. Studio v5 is unchanged.")?;
            ensure!(
                inspect(path)? == *expected,
                "The previous file has changed. Studio v5 is unchanged."
            );
            choice.studio_v5 = false;
        } else {
            if action == InstallAction::Missing && self.selected()?.is_some_and(|p| p.is_file()) {
                return Ok(());
            }
            if !choice.studio_v5 {
                if let Some(original) = self.original.as_ref() {
                    let previous = inspect(original)?;
                    ensure!(choice.previous.as_ref().is_none_or(|saved| *saved == previous),
                        "Your previous file has changed. Choose the new file as a session model to review it.");
                    ensure!(
                        previous != Self::expected_studio(),
                        "Studio v5 is already installed. No download needed."
                    );
                    choice.previous = Some(previous);
                }
            }
            install::install_model(&self.studio(), cancel, progress)?;
            choice.studio_v5 = true;
        }
        self.save(&choice, cancel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(path: &Path, byte: u8) -> Result<()> {
        let mut bytes = b"GGUF".to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.extend(2u64.to_le_bytes());
        bytes.extend(1u64.to_le_bytes());
        bytes.extend([byte; 64]);
        fs::write(path, bytes)?;
        Ok(())
    }

    #[test]
    fn rollback_checks_the_original_and_never_falls_back() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let original = dir.path().join("Café local.gguf");
        fixture(&original, 1)?;
        let library = Library {
            dir: dir.path().into(),
            original: Some(original.clone()),
        };
        let first = library.for_launch(|_, _| Ok(()))?;
        let cancel = AtomicBool::new(false);
        let choice = Choice {
            studio_v5: true,
            previous: Some((&first).into()),
        };
        library.save(&choice, &cancel)?;
        assert!(library.state().can_revert);
        assert!(library.for_launch(|_, _| Ok(())).is_err());
        fixture(&original, 2)?;
        assert!(library
            .switch(InstallAction::Previous, &cancel, &|_| {})
            .is_err());
        assert_eq!(library.read()?, choice);
        fixture(&original, 1)?;
        cancel.store(true, Ordering::SeqCst);
        assert!(library
            .switch(InstallAction::Previous, &cancel, &|_| {})
            .is_err());
        assert_eq!(library.read()?, choice);
        cancel.store(false, Ordering::SeqCst);
        library.switch(InstallAction::Previous, &cancel, &|_| {})?;
        assert_eq!(library.for_launch(|_, _| Ok(()))?, first);
        fixture(&original, 3)?;
        assert!(library.for_launch(|_, _| Ok(())).is_err());
        fs::write(library.marker(), b"not a choice")?;
        assert!(library.state().issue.is_some());
        assert!(library.selected().is_err());
        Ok(())
    }

    #[test]
    #[ignore = "downloads the pinned 3.3 GB model and runtime to an isolated, temporary profile"]
    fn live_install_resume_launch_and_restore() -> Result<()> {
        use super::super::SlmManager;
        let home = PathBuf::from(std::env::var("SCOUT_TEST_HOME")?);
        ensure!(
            crate::app_data_root() == home.join("profile") && !crate::app_data_root().exists(),
            "Use a new empty scout-e2e-* folder under the temp directory."
        );
        let library = Library::new(None);
        let original = library.dir.join(&RELEASE.model.name);
        fs::create_dir_all(&library.dir)?;
        let source = PathBuf::from(std::env::var("SCOUT_TEST_PREVIOUS")?);
        fs::copy(source, &original)?;
        let manager = SlmManager::new();
        ensure!(manager.find_model_path().as_deref() == Some(original.as_path()));
        let old = manager.inspect_installed_model()?.model_sha256;
        install::install_runtime(&AtomicBool::new(false), &|_| {})?;
        ensure!(
            manager.find_llama_server()
                == Some(
                    install::bin_dir()
                        .join(install::RUNTIME_DIR)
                        .join("llama-server.exe")
                )
        );
        let stopped = manager.install_local(InstallAction::StudioV5, &|p| {
            if p.phase == "downloading" && p.received >= 1_000_000 {
                manager.cancel_install();
            }
        });
        ensure!(stopped.unwrap_err().to_string().contains("cancelled"));
        ensure!(manager.inspect_installed_model()?.model_sha256 == old);
        ensure!(
            !library.studio().exists() && library.studio().with_extension("gguf.part").exists()
        );
        println!("Interrupted with previous model unchanged. Resuming...");
        let installed = manager.install_local(InstallAction::StudioV5, &|_| {})?;
        ensure!(installed.release.studio_active && installed.release.can_revert);
        let active = manager.start_local_slm(None)?;
        ensure!(
            active.running && active.model_sha256.as_deref() == Some(RELEASE.model.sha256.as_str())
        );
        ensure!(manager
            .install_local(InstallAction::Previous, &|_| {})
            .is_err());
        let old_key = manager.session_key()?;
        ensure!(!serde_json::to_string(&active)?.contains(&old_key));
        manager.stop_local_slm();
        ensure!(manager.session_key().is_err());
        manager.start_local_slm(None)?;
        ensure!(manager.session_key()? != old_key);
        let stale = ureq::AgentBuilder::new().redirects(0).build()
            .get(&format!("{}/models", super::super::local_api()))
            .set("Authorization", &format!("Bearer {old_key}"))
            .timeout(std::time::Duration::from_secs(3))
            .call();
        manager.stop_local_slm();
        ensure!(matches!(stale, Err(ureq::Error::Status(401, _))));
        drop(manager);
        let reopened = SlmManager::new();
        ensure!(reopened.status().release.studio_active);
        reopened.install_local(InstallAction::Previous, &|_| {})?;
        ensure!(reopened.inspect_installed_model()?.model_sha256 == old);
        ensure!(library.studio().is_file());
        reopened.install_local(InstallAction::StudioV5, &|_| {})?;
        ensure!(reopened.status().release.can_revert);
        println!("Pinned runtime, v5 launch, restart, rollback and cached switch passed.");
        Ok(())
    }
}
