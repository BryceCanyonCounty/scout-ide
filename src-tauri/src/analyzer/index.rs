use super::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub file_path: String,
    pub resource: String,
    pub line: usize,
    pub owner: String,
    pub detail: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Facts {
    pub modified: u128,
    pub size: u64,
    pub events: Vec<EventNode>,
    pub diagnostics: Vec<Diagnostic>,
    pub symbols: Vec<Symbol>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Index {
    pub key: String,
    pub files: HashMap<String, Facts>,
    #[serde(default)]
    pub versions: BTreeMap<String, String>,
}

pub static CURRENT: Lazy<Mutex<Index>> = Lazy::new(|| Mutex::new(Index::default()));

impl Index {
    pub fn load(root: &Path, version: &str) -> Self {
        let key = format!("{}|{}|v1", root.display(), version);
        let mut current = CURRENT.lock().unwrap();
        if current.key == key {
            return std::mem::take(&mut *current);
        }
        let index = Self {
            key,
            ..Default::default()
        };
        #[cfg(windows)]
        if let Some(saved) = fs::read(index.path())
            .ok()
            .and_then(|v| crate::secrets::store::unseal(&v))
            .and_then(|v| serde_json::from_slice::<Index>(&v).ok())
        {
            if saved.key == index.key {
                return saved;
            }
        }
        index
    }
    fn path(&self) -> PathBuf {
        crate::app_data_root().join("index").join(
            Sha256::digest(self.key.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                + ".bin",
        )
    }
    pub fn publish(self, changed: bool) {
        #[cfg(windows)]
        if changed {
            if let Some(bytes) = serde_json::to_vec(&self)
                .ok()
                .and_then(|v| crate::secrets::store::seal(&v).ok())
            {
                let _ = crate::workspace::atomic_write(&self.path(), &bytes);
            }
        }
        *CURRENT.lock().unwrap() = self;
    }
}

pub fn related(root: &str, prompt: &str, active: &str) -> String {
    let index = CURRENT.lock().unwrap();
    if !index.key.starts_with(&format!("{root}|")) {
        return String::new();
    }
    let text = prompt.to_lowercase();
    let names: BTreeSet<_> = index
        .files
        .get(active)
        .into_iter()
        .flat_map(|f| f.symbols.iter().map(|s| &s.name))
        .collect();
    let mut hits: Vec<_> = index
        .files
        .values()
        .flat_map(|f| &f.symbols)
        .filter_map(|s| {
            let explicit = text.contains(&s.name.to_lowercase());
            if !explicit && !(s.file_path != active && names.contains(&s.name)) {
                return None;
            }
            let rel = Path::new(&s.file_path).strip_prefix(root).ok()?;
            Some((
                !explicit,
                format!(
                    "{} {} {} {}:{} {}",
                    s.kind,
                    s.name,
                    s.detail,
                    rel.display(),
                    s.line,
                    s.owner
                ),
            ))
        })
        .collect();
    hits.sort();
    let versions = index
        .versions
        .iter()
        .filter(|(name, _)| {
            text.contains(&name.to_lowercase()) || name.contains("core") || name.contains("sql")
        })
        .take(8)
        .map(|(name, v)| {
            format!(
                "Manifest {name} version {}",
                v.chars().take(60).collect::<String>()
            )
        });
    versions
        .chain(
            hits.into_iter()
                .take(12)
                .map(|(_, line)| line.chars().take(200).collect::<String>()),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

static PAIRS: Lazy<Vec<(&str, Regex)>> = Lazy::new(|| {
    vec![
    ("function", Regex::new(r"\bfunction\s+([\w.:]+)\s*\(([^)]*)\)").unwrap()),
    ("callback", Regex::new(r#"RegisterNUICallback\s*\(\s*['"]([\w.:-]+)"#).unwrap()),
    ("table", Regex::new(r#"(?i)\b(?:FROM|JOIN|INTO|UPDATE|CREATE\s+TABLE(?:\s+IF\s+NOT\s+EXISTS)?)\s+`?(\w+)"#).unwrap()),
    ("native", Regex::new(r"InvokeNative\s*\(\s*(0x[a-fA-F0-9]+)").unwrap()),
    ("consumer", Regex::new(r#"exports(?:\[['"]|\.)([\w-]+)(?:['"]\])?[.:](\w+)"#).unwrap()),
    ("call", Regex::new(r"\b([A-Za-z_]\w*)\s*\(").unwrap()),
]
});
static HANDLER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?:RegisterNetEvent|AddEventHandler|RegisterNUICallback)\s*\(\s*['"]([\w.:/-]+)['"](?:\s*,\s*function\s*\(([^)]*)\))?"#).unwrap()
});

pub fn parse(
    content: &str,
    path: &str,
    resource: &str,
    lua: bool,
    redlookup: Option<&RedLookupEngine>,
) -> Facts {
    let mut f = Facts::default();
    if lua {
        let context = classify_file_context(path);
        extract_events(content, resource, path, &context, &mut f.events);
        f.diagnostics = lint_lua_content(path, content, &context, redlookup);
    }
    let mut owner = String::new();
    let mut args = HashMap::new();
    for (i, line) in content.lines().enumerate() {
        if line.trim_start().starts_with("--") {
            continue;
        }
        if let Some(c) = HANDLER.captures(line) {
            owner = c[1].to_string();
            if let Some(params) = c.get(2) {
                args.insert(i + 1, params.as_str().to_owned());
            }
        }
        for (kind, re) in PAIRS.iter() {
            if !lua && *kind != "table" {
                continue;
            }
            for cap in re.captures_iter(line) {
                let name = cap[1].to_owned();
                if *kind == "call"
                    && (line.contains("function ")
                        || ["if", "for", "while", "function"].contains(&name.as_str()))
                {
                    continue;
                }
                f.symbols.push(Symbol {
                    name,
                    kind: kind.to_string(),
                    file_path: path.into(),
                    resource: resource.into(),
                    line: i + 1,
                    owner: owner.clone(),
                    detail: cap
                        .get(2)
                        .map_or(String::new(), |v| v.as_str().chars().take(120).collect()),
                });
            }
        }
        if line.trim().starts_with("end)") {
            owner.clear();
        }
    }
    for e in &f.events {
        f.symbols.push(Symbol {
            name: e.name.clone(),
            kind: e.kind.clone(),
            file_path: path.into(),
            resource: resource.into(),
            line: e.line,
            detail: args.get(&e.line).cloned().unwrap_or_default(),
            owner: String::new(),
        });
    }
    f
}

pub fn manifest(text: &str) -> (Vec<String>, Option<String>) {
    static DEPS: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r#"(?s)\b(?:dependency|dependencies)\s*\(?\s*(\{[^}]*\}|['"][^'"]+['"])"#)
            .unwrap()
    });
    static ENTRY: Lazy<Regex> = Lazy::new(|| Regex::new(r#"['"]([^'"]+)['"]"#).unwrap());
    static IMPORT: Lazy<Regex> = Lazy::new(|| Regex::new(r#"['"]@([\w-]+)/"#).unwrap());
    static VERSION: Lazy<Regex> =
        Lazy::new(|| Regex::new(r#"\bversion\s*\(?\s*['"]([^'"]+)"#).unwrap());
    let source = text
        .lines()
        .map(|l| l.split("--").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let mut deps = BTreeSet::new();
    for section in DEPS.captures_iter(&source) {
        for item in ENTRY.captures_iter(&section[1]) {
            if !item[1].starts_with('/') {
                deps.insert(item[1].to_owned());
            }
        }
    }
    for item in IMPORT.captures_iter(&source) {
        deps.insert(item[1].to_owned());
    }
    (
        deps.into_iter().collect(),
        VERSION.captures(&source).map(|c| c[1].to_string()),
    )
}

#[test]
fn parses_manifest_and_usage() {
    let (deps, version) = manifest("version '2.1'\ndependencies { 'my-library', 'feather-sql', 'oxmysql' }\n-- dependency 'ignored'\nclient_script '@custom/client.lua'");
    assert_eq!(deps, ["custom", "feather-sql", "my-library", "oxmysql"]);
    assert_eq!(version.as_deref(), Some("2.1"));
    let facts = parse(
        "RegisterNetEvent('store:open', function(id)\n MySQL.query('SELECT * FROM stores')\nend)",
        "server.lua",
        "store",
        true,
        None,
    );
    assert!(facts
        .symbols
        .iter()
        .any(|s| s.owner == "store:open" && s.name == "stores"));
}
