//! Build a bounded, read-only snapshot. The worker receives no absolute host paths or file handles.
use super::package::Manifest;
use crate::harness::{
    checkpoints::FileEdit,
    paths::{resolve_in_workspace, Access},
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const FILE_LIMIT: usize = 256 * 1024;
const SNAPSHOT_LIMIT: usize = 2 * 1024 * 1024;
const ENTRY_LIMIT: usize = 160;

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Editor {
    pub path: String,
    pub content: String,
    pub line: u32,
    pub column: u32,
    #[serde(default)]
    pub selection: String,
}
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct DebugEvent {
    pub side: crate::hmr::live::Side,
    pub resource: String,
    pub line: u32,
}
#[derive(Clone, Deserialize, Serialize, Default)]
pub struct ContextData {
    pub event: String,
    pub command: Option<String>,
    pub input: Option<String>,
    pub settings: BTreeMap<String, Value>,
    pub editor: Option<Editor>,
    pub debug: Option<DebugEvent>,
    pub truncated: bool,
}
#[derive(Deserialize)]
pub struct Invocation {
    pub root: String,
    pub id: String,
    pub fingerprint: String,
    pub event: String,
    pub command: Option<String>,
    pub input: Option<String>,
    pub editor: Option<Editor>,
    pub debug: Option<DebugEvent>,
}

pub fn eligible(rel: &str) -> bool {
    !rel.is_empty()
        && rel.len() <= 400
        && !rel.contains(['\\', ':'])
        && rel.split('/').all(|part| {
            let folded = part.to_ascii_lowercase();
            !part.starts_with('.')
                && !part.is_empty()
                && !part.ends_with(['.', ' '])
                && !part.chars().any(char::is_control)
                && !matches!(
                    folded.as_str(),
                    "node_modules"
                        | "dist"
                        | "cache"
                        | "target"
                        | "_scout_releases"
                        | "vendor"
                        | "build"
                )
        })
        && matches!(
            rel.rsplit_once('.')
                .map(|(_, v)| v.to_ascii_lowercase())
                .as_deref(),
            Some("lua" | "js" | "ts" | "html" | "vue" | "css" | "sql")
        )
}

fn scoped(root: &str, rel: &str, access: Access) -> Result<PathBuf> {
    ensure!(
        eligible(rel),
        "Choose a relative source file in the open workspace."
    );
    resolve_in_workspace(Some(root), rel, access).map_err(anyhow::Error::msg)
}
fn read(path: &Path) -> Option<String> {
    if !path.symlink_metadata().ok()?.is_file() || path.metadata().ok()?.len() > FILE_LIMIT as u64 {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    (!text.contains('\0') && !crate::hmr::live::has_probe(text.as_bytes())).then_some(text)
}

pub struct Snapshot {
    pub ctx: ContextData,
    pub files: BTreeMap<String, String>,
    pub path: Option<String>,
}
impl Snapshot {
    pub fn build(m: &Manifest, r: &Invocation, settings: BTreeMap<String, Value>) -> Result<Self> {
        let mut ctx = ContextData {
            event: r.event.clone(),
            settings,
            ..Default::default()
        };
        match r.event.as_str() {
            "activate" | "deactivate" => {}
            "command" => {
                let cmd = m
                    .commands
                    .iter()
                    .find(|v| Some(&v.id) == r.command.as_ref())
                    .context("Unknown plugin command.")?;
                ctx.command = Some(cmd.id.clone());
                if cmd.input.is_some() {
                    ensure!(
                        r.input.as_ref().is_none_or(|s| s.len() <= 4096),
                        "Plugin input too long."
                    );
                    ctx.input = r.input.clone();
                }
            }
            _ => {
                ensure!(
                    m.events.contains(&r.event),
                    "The plugin did not register this event."
                );
                if r.event == "debug_pause" && m.has("debug.observe") {
                    ctx.debug = r.debug.clone();
                }
            }
        }
        let root = Path::new(&r.root);
        let mut path = None;
        let mut files = BTreeMap::new();
        if m.has("editor.read") && matches!(r.event.as_str(), "open" | "save" | "command") {
            if let Some(e) = &r.editor {
                let p = resolve_in_workspace(Some(&r.root), &e.path, Access::Read)
                    .map_err(anyhow::Error::msg)?;
                let rel = p.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                if eligible(&rel)
                    && e.content.len() <= FILE_LIMIT
                    && e.selection.len() <= FILE_LIMIT
                {
                    if let Some(base) = read(&p) {
                        files.insert(rel.clone(), base);
                        path = Some(e.path.clone());
                        ctx.editor = Some(Editor {
                            path: rel,
                            // The editor may still be reporting the previous tab's selection.
                            selection: if e.content.contains(&e.selection) {
                                e.selection.clone()
                            } else {
                                String::new()
                            },
                            ..e.clone()
                        });
                    }
                }
            }
        }
        if m.has("workspace.read") && r.event == "command" {
            let mut size = files.values().map(String::len).sum::<usize>();
            let mut entries = walkdir::WalkDir::new(root)
                .follow_links(false)
                .sort_by_file_name()
                .max_depth(24)
                .into_iter()
                .filter_entry(|e| {
                    e.depth() == 0
                        || (!e.file_name().to_string_lossy().starts_with('.')
                            && !matches!(
                                e.file_name().to_string_lossy().as_ref(),
                                "target"
                                    | "node_modules"
                                    | "dist"
                                    | "cache"
                                    | "vendor"
                                    | "build"
                                    | "_scout_releases"
                            ))
                });
            for (i, entry) in (&mut entries).enumerate() {
                if i >= 4000 || files.len() >= ENTRY_LIMIT {
                    ctx.truncated = true;
                    break;
                }
                let Ok(e) = entry else { continue };
                if !e.file_type().is_file() {
                    continue;
                }
                let rel = e
                    .path()
                    .strip_prefix(root)?
                    .to_string_lossy()
                    .replace('\\', "/");
                if files.contains_key(&rel) {
                    continue;
                }
                let Ok(p) = scoped(&r.root, &rel, Access::Read) else {
                    continue;
                };
                if let Some(text) = read(&p) {
                    if size + text.len() > SNAPSHOT_LIMIT {
                        ctx.truncated = true;
                        break;
                    }
                    size += text.len();
                    files.insert(rel, text);
                }
            }
        }
        Ok(Self { ctx, files, path })
    }
    pub fn proposals(
        &self,
        m: &Manifest,
        root: &str,
        edits: BTreeMap<String, String>,
    ) -> Result<Vec<FileEdit>> {
        if edits.is_empty() {
            return Ok(vec![]);
        }
        ensure!(
            self.ctx.event == "command" && m.has("changes.propose"),
            "Only a user command may propose changes."
        );
        ensure!(edits.len() <= 16, "Too many proposed files.");
        let mut proposed = vec![];
        for (rel, content) in edits {
            ensure!(
                content.len() <= FILE_LIMIT && !content.contains('\0'),
                "Expected text under 256 KiB."
            );
            let path = scoped(root, &rel, Access::Write)?;
            let expected = self.files.get(&rel).cloned();
            if expected.is_none() {
                ensure!(
                    m.has("workspace.read") && !path.try_exists()?,
                    "Plugin cannot replace a file outside its original snapshot."
                );
            }
            let content = if expected.as_deref().is_some_and(|e| e.contains("\r\n")) {
                content.replace("\r\n", "\n").replace('\n', "\r\n")
            } else {
                content
            };
            if expected.as_ref() != Some(&content) {
                proposed.push(FileEdit {
                    path: path.display().to_string(),
                    expected,
                    content,
                });
            }
        }
        Ok(proposed)
    }
}
