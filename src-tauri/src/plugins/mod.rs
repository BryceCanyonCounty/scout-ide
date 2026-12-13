//! Local plugins. Installing never grants capabilities. Consent is bound to both the
//! canonical workspace and package digest and is revoked on update or rollback.
mod context;
mod package;
mod studio;
mod runtime;
pub use runtime::worker_main;

use crate::{analyzer::Diagnostic, harness::checkpoints::FileEdit};
use anyhow::{ensure, Context, Result};
use context::{Invocation, Snapshot};
use package::{Package, Preview};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

type Settings = BTreeMap<String, Value>;
type Registry = BTreeMap<String, Installed>;

#[derive(Serialize, Deserialize, Default)]
struct Grant {
    approved: Option<String>,
    storage: runtime::Storage,
    settings: Settings,
    failures: u8,
}
#[derive(Serialize, Deserialize)]
struct Installed {
    current: Package,
    previous: Option<Package>,
    spaces: BTreeMap<String, Grant>,
}

#[derive(Serialize)]
pub struct Summary {
    #[serde(flatten)]
    preview: Preview,
    enabled: bool,
    previous: Option<String>,
    settings: Settings,
    failures: u8,
}

#[derive(Serialize, Debug)]
pub struct Response {
    pub notifications: Vec<String>,
    pub panel: Option<runtime::Panel>,
    pub diagnostics: Vec<Diagnostic>,
    pub edits: Vec<FileEdit>,
    pub truncated: bool,
}

#[derive(Deserialize)]
pub struct Change {
    root: String,
    id: String,
    fingerprint: String,
    action: String,
    settings: Option<Settings>,
}

pub struct Plugins {
    database: PathBuf,
    exe: PathBuf,
    guard: Mutex<()>,
    run: fn(&Path, runtime::Request) -> Result<runtime::Effects>,
}

fn space(root: &str) -> Result<String> {
    let path = Path::new(root);
    ensure!(
        path.is_absolute() && path.is_dir(),
        "Open a local workspace first."
    );
    let path = path.canonicalize()?;
    let key = path.to_str().context("The workspace needs a UTF-8 path.")?;
    Ok(package::digest(key.as_bytes()))
}

impl Plugins {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            database: folder.join("plugins-v1.bin"),
            exe: std::env::current_exe().unwrap_or_default(),
            guard: Mutex::new(()),
            run: runtime::run,
        }
    }

    fn read(&self) -> Result<Registry> {
        if !self.database.try_exists()? {
            return Ok(Registry::new());
        }
        #[cfg(windows)]
        {
            let bytes = fs::read(&self.database)?;
            let plain = crate::secrets::store::unseal(&bytes)
                .context("Cannot decrypt installed plugins.")?;
            Ok(serde_json::from_slice(&plain)?)
        }
        #[cfg(not(windows))]
        anyhow::bail!("The plugin store needs Windows account encryption.")
    }

    fn write(&self, registry: &Registry) -> Result<()> {
        #[cfg(windows)]
        {
            let data = serde_json::to_vec(registry)?;
            ensure!(
                data.len() <= 32 * 1024 * 1024,
                "Plugin storage is full. Uninstall unused plugins."
            );
            crate::workspace::atomic_write(&self.database, &crate::secrets::store::seal(&data)?)
        }
        #[cfg(not(windows))]
        anyhow::bail!("The plugin store needs Windows account encryption.")
    }

    fn install(&self, raw: &str, fingerprint: &str, replace: Option<String>) -> Result<()> {
        let package = Package::parse(raw)?;
        ensure!(
            package.fingerprint() == fingerprint,
            "Package changed since review."
        );
        let _guard = self.guard.lock().unwrap();
        let mut registry = self.read()?;
        let id = package.manifest.id.clone();
        if let Some(item) = registry.get_mut(&id) {
            ensure!(
                replace == Some(item.current.fingerprint()),
                "The installed version changed. Review again."
            );
            let old = semver::Version::parse(&item.current.manifest.version)?;
            ensure!(
                semver::Version::parse(&package.manifest.version)?
                    .cmp_precedence(&old)
                    .is_gt(),
                "Choose a newer version of this plugin."
            );
            item.previous = Some(std::mem::replace(&mut item.current, package));
            // Data from an earlier version is never inherited by a replacement.
            item.spaces.clear();
        } else {
            ensure!(replace.is_none(), "This plugin is no longer installed.");
            ensure!(
                registry.len() < package::MAX_INSTALLED,
                "At most 32 installed plugins."
            );
            registry.insert(
                id,
                Installed {
                    current: package,
                    previous: None,
                    spaces: BTreeMap::new(),
                },
            );
        }
        self.write(&registry)
    }

    fn list(&self, root: Option<&str>) -> Result<Vec<Summary>> {
        let _guard = self.guard.lock().unwrap();
        let scope = root.map(space).transpose()?;
        self.read()?
            .values()
            .map(|item| {
                let preview = item.current.preview();
                let grant = scope.as_ref().and_then(|s| item.spaces.get(s));
                let settings = preview
                    .manifest
                    .config(&grant.map(|g| g.settings.clone()).unwrap_or_default())?;
                let enabled =
                    grant.is_some_and(|g| g.approved.as_ref() == Some(&preview.fingerprint));
                Ok(Summary {
                    preview,
                    enabled,
                    settings,
                    previous: item.previous.as_ref().map(|p| p.manifest.version.clone()),
                    failures: grant.map_or(0, |g| g.failures),
                })
            })
            .collect()
    }

    fn change(&self, c: Change) -> Result<()> {
        let _guard = self.guard.lock().unwrap();
        let mut registry = self.read()?;
        let current = registry.get(&c.id).context("Plugin no longer installed.")?;
        ensure!(
            current.current.fingerprint() == c.fingerprint,
            "Installed package changed. Review again."
        );
        if c.action == "uninstall" {
            registry.remove(&c.id);
        } else if c.action == "rollback" {
            let item = registry.get_mut(&c.id).unwrap();
            item.current = item.previous.take().context("No previous version.")?;
            item.spaces.clear();
        } else {
            let scope = space(&c.root)?;
            if c.action == "enable" {
                let others = registry
                    .iter()
                    .filter(|(id, i)| {
                        *id != &c.id && i.spaces.get(&scope).is_some_and(|s| s.approved.is_some())
                    })
                    .count();
                ensure!(
                    others < package::MAX_ENABLED,
                    "At most 12 plugins active per folder."
                );
            }
            let item = registry.get_mut(&c.id).unwrap();
            let settings = &item.current.manifest;
            let g = item.spaces.entry(scope).or_default();
            match c.action.as_str() {
                "enable" => {
                    g.approved = Some(c.fingerprint);
                    g.failures = 0;
                }
                "disable" => g.approved = None,
                "settings" => {
                    g.settings =
                        settings.config(&c.settings.context("Missing plugin settings.")?)?
                }
                "clear" => {
                    g.storage.clear();
                    g.settings.clear();
                }
                _ => anyhow::bail!("Unknown plugin operation."),
            }
        }
        self.write(&registry)
    }

    fn invoke(&self, r: Invocation) -> Result<Response> {
        let _guard = self.guard.lock().unwrap();
        let mut registry = self.read()?;
        let item = registry.get_mut(&r.id).context("Plugin not installed.")?;
        let scope = space(&r.root)?;
        let grant = item
            .spaces
            .get_mut(&scope)
            .context("Enable the plugin for this folder first.")?;
        ensure!(
            grant.approved.as_ref() == Some(&r.fingerprint)
                && r.fingerprint == item.current.fingerprint(),
            "Plugin permission expired. Review again."
        );
        let manifest = &item.current.manifest;
        let snap = Snapshot::build(manifest, &r, manifest.config(&grant.settings)?)?;
        let call = runtime::Request {
            package: item.current.clone(),
            ctx: snap.ctx.clone(),
            files: snap.files.clone(),
            storage: grant.storage.clone(),
        };
        let result = (|| -> Result<_> {
            let output = (self.run)(&self.exe, call)?;
            let edits = snap.proposals(manifest, &r.root, output.edits)?;
            let mut diagnostics = Vec::new();
            if let Some(path) = &snap.path {
                for issue in output.diagnostics {
                    diagnostics.push(Diagnostic {
                        code: manifest.id.clone(),
                        severity: issue.severity,
                        category: "plugin".into(),
                        message: issue.message,
                        suggestion: None,
                        file_path: path.clone(),
                        line: issue.line as usize,
                        col: 1,
                        end_col: 2,
                    });
                }
            }
            let response = Response {
                diagnostics,
                notifications: output.notifications,
                panel: output.panel,
                edits,
                truncated: snap.ctx.truncated,
            };
            Ok((response, output.storage))
        })();
        match result {
            Ok((response, storage)) => {
                if grant.failures > 0 || (manifest.has("storage") && grant.storage != storage) {
                    grant.failures = 0;
                    grant.storage = storage;
                    self.write(&registry)?;
                }
                Ok(response)
            }
            Err(err) => {
                grant.failures += 1;
                let disabled = r.event == "activate" || grant.failures >= 3;
                if disabled {
                    grant.approved = None;
                }
                self.write(&registry)?;
                if disabled {
                    Err(err
                        .context("Plugin disabled after a failed activation or repeated errors."))
                } else {
                    Err(err)
                }
            }
        }
    }
}

/// The packaging CLI and the desktop share the same parser and identity calculation.
/// Check syntax only. A plugin author can explicitly run the worker with plugin:check.
pub fn inspect_main() {
    use std::io::Read;
    let mut raw = String::new();
    let result = std::io::stdin()
        .take(package::MAX_PACKAGE as u64 + 1)
        .read_to_string(&mut raw)
        .map_err(|_| String::from("Expected a UTF-8 Scout plugin."))
        .and_then(|_| plugin_inspect(raw));
    let _ = serde_json::to_writer(std::io::stdout(), &result);
}

#[tauri::command(async)]
pub fn plugin_inspect(raw: String) -> Result<Preview, String> {
    Package::parse(&raw)
        .map(|p| p.preview())
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
pub fn plugin_install(
    state: tauri::State<'_, std::sync::Arc<Plugins>>,
    raw: String,
    fingerprint: String,
    replace: Option<String>,
) -> Result<(), String> {
    state
        .install(&raw, &fingerprint, replace)
        .map_err(|e| format!("{e:#}"))
}
#[tauri::command(async)]
pub fn plugin_list(
    state: tauri::State<'_, std::sync::Arc<Plugins>>,
    root: Option<String>,
) -> Result<Vec<Summary>, String> {
    state.list(root.as_deref()).map_err(|e| format!("{e:#}"))
}
#[tauri::command(async)]
pub fn plugin_change(
    state: tauri::State<'_, std::sync::Arc<Plugins>>,
    change: Change,
) -> Result<(), String> {
    state.change(change).map_err(|e| format!("{e:#}"))
}
#[tauri::command(async)]
pub async fn plugin_run(
    state: tauri::State<'_, std::sync::Arc<Plugins>>,
    request: Invocation,
) -> Result<Response, String> {
    let host = state.inner().clone();
    tokio::task::spawn_blocking(move || host.invoke(request))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests;
