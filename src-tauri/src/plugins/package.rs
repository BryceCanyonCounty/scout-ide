use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const API: u32 = 1;
pub const MAX_PACKAGE: usize = 256 * 1024;
pub const MAX_SOURCE: usize = 128 * 1024;
pub const MAX_INSTALLED: usize = 32;
pub const MAX_ENABLED: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub manifest: Manifest,
    pub main: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub api: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default)]
    pub commands: Vec<CommandSpec>,
    #[serde(default)]
    pub settings: Vec<Setting>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub studio: Option<super::studio::Studio>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub input: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub key: String,
    pub label: String,
    pub default: Value,
}
#[derive(Serialize, Clone)]
pub struct Preview {
    pub manifest: Manifest,
    pub fingerprint: String,
}

pub fn plain(s: &str, max: usize) -> bool {
    !s.trim().is_empty()
        && s.len() <= max
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
pub fn key(s: &str) -> bool {
    s.len() <= 48
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && !matches!(s, "constructor" | "prototype")
}
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn unique(values: &[String], allowed: &[&str]) -> bool {
    let mut seen = BTreeSet::new();
    values
        .iter()
        .all(|v| allowed.contains(&v.as_str()) && seen.insert(v))
}

impl Manifest {
    pub fn has(&self, permission: &str) -> bool {
        self.permissions.iter().any(|v| v == permission)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.api == API,
            "This plugin requires API {}. This build supports API {API}.",
            self.api
        );
        ensure!(
            self.id.len() <= 96 && self.id.contains('.') && self.id.split('.').all(key),
            "Use a lowercase publisher.plugin identifier."
        );
        ensure!(
            plain(&self.name, 72) && plain(&self.description, 320),
            "Invalid plugin name or description."
        );
        ensure!(
            self.version.len() <= 40 && semver::Version::parse(&self.version).is_ok(),
            "Use a semantic version."
        );
        ensure!(
            unique(
                &self.permissions,
                &[
                    "editor.read",
                    "workspace.read",
                    "changes.propose",
                    "storage",
                    "diagnostics",
                    "panel",
                    "debug.observe",
                    "studio.extend"
                ]
            ),
            "Unknown or repeated plugin permission."
        );
        ensure!(
            unique(&self.events, &["open", "save", "debug_pause"]),
            "Unknown or repeated plugin event."
        );
        ensure!(
            !self.events.iter().any(|e| e == "debug_pause") || self.has("debug.observe"),
            "The debug_pause event needs debug.observe."
        );
        ensure!(
            !self.has("diagnostics") || self.has("editor.read"),
            "Diagnostics need editor.read."
        );
        ensure!(
            !self.has("changes.propose") || self.has("editor.read") || self.has("workspace.read"),
            "Proposals require access to the editor or source files."
        );
        ensure!(
            self.commands.len() <= 24 && self.settings.len() <= 20,
            "Too many commands or settings."
        );
        if let Some(studio)=&self.studio {
            ensure!(self.has("studio.extend"),"Studio additions require studio.extend.");
            studio.validate()?;
        } else {
            ensure!(!self.has("studio.extend"),"The studio.extend permission needs a Studio contribution.");
        }
        let mut keys = BTreeSet::new();
        for cmd in &self.commands {
            ensure!(
                key(&cmd.id)
                    && keys.insert(&cmd.id)
                    && plain(&cmd.title, 90)
                    && cmd.input.as_ref().is_none_or(|v| plain(v, 120)),
                "Invalid or repeated plugin command."
            );
        }
        keys.clear();
        for field in &self.settings {
            ensure!(
                key(&field.key)
                    && keys.insert(&field.key)
                    && plain(&field.label, 100)
                    && field.accepts(&field.default),
                "Invalid or repeated plugin setting."
            );
        }
        Ok(())
    }
    pub fn config(&self, values: &BTreeMap<String, Value>) -> Result<BTreeMap<String, Value>> {
        ensure!(
            values
                .keys()
                .all(|key| self.settings.iter().any(|f| f.key == *key)),
            "Unknown setting."
        );
        self.settings
            .iter()
            .map(|f| {
                let v = values.get(&f.key).unwrap_or(&f.default);
                ensure!(f.accepts(v), "Invalid setting for {}.", f.label);
                Ok((f.key.clone(), v.clone()))
            })
            .collect()
    }
}

impl Setting {
    fn accepts(&self, v: &Value) -> bool {
        match (&self.default, v) {
            (Value::String(_), Value::String(s)) => s.len() <= 1024,
            (Value::Bool(_), Value::Bool(_)) => true,
            (Value::Number(_), Value::Number(_)) => v.as_f64().is_some_and(f64::is_finite),
            _ => false,
        }
    }
}

impl Package {
    pub fn parse(raw: &str) -> Result<Self> {
        ensure!(raw.len() <= MAX_PACKAGE, "Plugin exceeds 256 KiB.");
        let pack: Self = serde_json::from_str(raw.trim_start_matches('\u{feff}'))?;
        pack.manifest.validate()?;
        ensure!(
            !pack.main.trim().is_empty()
                && pack.main.len() <= MAX_SOURCE
                && !pack.main.contains('\0'),
            "Expected a Lua text entry point under 128 KiB."
        );
        // No top-level code runs during inspection or installation.
        let lua = mlua::Lua::new();
        lua.set_memory_limit(12 * 1024 * 1024)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        lua.load(&pack.main)
            .set_name("main.lua")
            .set_mode(mlua::ChunkMode::Text)
            .into_function()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(pack)
    }
    pub fn fingerprint(&self) -> String {
        digest(&serde_json::to_vec(self).expect("serializable package"))
    }
    pub fn preview(&self) -> Preview {
        Preview {
            manifest: self.manifest.clone(),
            fingerprint: self.fingerprint(),
        }
    }
}
