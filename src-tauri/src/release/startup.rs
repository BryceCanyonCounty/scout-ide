//! A narrow, reviewable edit. server.cfg can contain secrets. Only the managed lines and
//! a revision token leave this module. There is no second copy of the config in history.
use super::{audit_release, release_digest};
use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

static EDIT: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
pub struct StartupPlan {
    pub config_path: String,
    pub action: &'static str,
    pub token: String,
    pub lines: Vec<String>,
    pub includes_other_files: bool,
    pub absent_dependencies: Vec<String>,
}

fn server_path(script: &Path) -> Result<(PathBuf, Vec<String>)> {
    let mut groups = Vec::new();
    for dir in script.ancestors().skip(1) {
        let name = dir.file_name().and_then(|x| x.to_str()).unwrap_or("");
        if name.eq_ignore_ascii_case("resources") {
            let config = dir
                .parent()
                .context("Missing server folder")?
                .join("server.cfg");
            let meta=fs::symlink_metadata(&config).context("No server.cfg alongside resources. Extract the ZIP to a private test server first.")?;
            ensure!(
                meta.is_file() && meta.len() <= 4 * 1024 * 1024,
                "Choose a server with a regular server.cfg under 4 MB."
            );
            return Ok((config, groups));
        }
        if !(name.starts_with('[') && name.ends_with(']')) {
            break;
        }
        groups.push(name.to_ascii_lowercase());
    }
    bail!("Open the installed script under a test server’s resources folder to manage startup.")
}

fn switches(source: &str) -> impl Iterator<Item = (String, String)> + '_ {
    source
        .trim_start_matches('\u{feff}')
        .lines()
        .flat_map(|line| line.split('#').next().unwrap_or("").split(';'))
        .filter_map(|line| {
            let mut terms = line.split_whitespace();
            Some((
                terms.next()?.to_ascii_lowercase(),
                terms.next()?.trim_matches(['"', '\'']).to_ascii_lowercase(),
            ))
        })
}

fn change(old: &str, name: &str, groups: &[String]) -> Result<(&'static str, String, Vec<String>)> {
    let marker = format!("# Scout test v1 {name} ");
    let command = format!("ensure {name}");
    let mut source = old.to_owned();
    let mut removed = None;
    for eol in ["\r\n", "\n"] {
        for mode in ["joined", "line"] {
            let title = format!("{marker}{mode}");
            let block = format!("{title}{eol}{command}{eol}");
            if let Some(i) = old.find(&block) {
                ensure!(
                    removed.is_none() && (i == 0 || old[..i].ends_with('\n')),
                    "The startup marker changed. Review server.cfg manually."
                );
                let end = i + block.len();
                let start = if mode == "joined" && end == old.len() && old[..i].ends_with(eol) {
                    i - eol.len()
                } else {
                    i
                };
                source.replace_range(start..end, "");
                removed = Some(vec![title, command.clone()]);
            }
        }
    }
    ensure!(
        !source.contains(&marker),
        "A Scout startup entry changed. Review server.cfg manually."
    );
    let key = name.to_ascii_lowercase();
    for (verb, arg) in switches(&source) {
        if matches!(verb.as_str(), "start" | "ensure" | "restart" | "stop")
            && (arg == key || groups.contains(&arg))
        {
            bail!("This script or its group already has a startup rule. Review server.cfg manually to preserve it.");
        }
    }
    if let Some(lines) = removed {
        return Ok(("remove", source, lines));
    }
    let eol = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let join = !old.is_empty() && !old.ends_with('\n');
    let title = format!("{marker}{}", if join { "joined" } else { "line" });
    if join {
        source.push_str(eol)
    }
    source.push_str(&format!("{title}{eol}{command}{eol}"));
    Ok(("add", source, vec![title, command]))
}

pub fn startup(target: &Path, expected: &str, apply: Option<&str>) -> Result<StartupPlan> {
    let _edit = EDIT
        .lock()
        .map_err(|_| anyhow::anyhow!("Startup edit unavailable"))?;
    ensure!(target.is_absolute(), "Choose a local resource folder.");
    let script = target.canonicalize()?;
    let name = script
        .file_name()
        .and_then(|s| s.to_str())
        .context("Missing script name")?;
    ensure!(
        !name.is_empty()
            && name.len() <= 100
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.')),
        "Use a simple resource name with letters, digits, dots, underscores or dashes."
    );
    let (config, groups) = server_path(&script)?;
    let old = fs::read_to_string(&config).context("Could not read a UTF-8 server.cfg.")?;
    ensure!(!old.contains('\0'), "Use UTF-8 for server.cfg.");
    let (action, next, lines) = change(&old, name, &groups)?;
    let audit = audit_release(&script)?;
    ensure!(
        audit.digest == expected,
        "Resource changed. Check the package again."
    );
    if action == "add" {
        ensure!(
            audit.has_fxmanifest && !audit.issues.iter().any(|i| i.severity == "error"),
            "Resolve package errors before enabling the script."
        );
    }
    let installed: Vec<_> = switches(&old)
        .filter(|(cmd, _)| matches!(cmd.as_str(), "start" | "ensure"))
        .map(|(_, arg)| arg)
        .collect();
    let absent_dependencies = audit
        .dependencies
        .into_iter()
        .filter(|dep| !dep.starts_with('/') && !installed.contains(&dep.to_ascii_lowercase()))
        .collect();
    let token: String = Sha256::new()
        .chain_update(b"scout-startup-v1\0")
        .chain_update(expected)
        .chain_update(old.as_bytes())
        .chain_update(action)
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if let Some(confirmed) = apply {
        ensure!(
            confirmed == token
                && release_digest(&script, &script)? == expected
                && fs::read(&config)? == old.as_bytes(),
            "Configuration or script changed. Preview startup again."
        );
        crate::workspace::atomic_write(&config, next.as_bytes())?;
        ensure!(
            fs::read(&config)? == next.as_bytes(),
            "Startup changed during the write. Review server.cfg manually."
        );
    }
    let includes_other_files = switches(&old).any(|(cmd, _)| cmd == "exec");
    Ok(StartupPlan {
        config_path: config
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned(),
        action,
        lines,
        token,
        includes_other_files,
        absent_dependencies,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    #[test]
    fn only_our_exact_lines_roundtrip() -> Result<()> {
        for old in [
            "",
            "\u{feff}# Test",
            "ensure chat\n",
            "ensure chat\r\n# more",
            "ensure chat\r\n",
            "# ensure market\n",
        ] {
            let (_, next, _) = change(old, "market", &[])?;
            let (_, original, _) = change(&next, "market", &[])?;
            assert_eq!(original, old);
            assert!(change(
                &next.replace("ensure market", "ensure another"),
                "market",
                &[]
            )
            .is_err());
            let updated = next + "ensure extra\n";
            let (_, later, _) = change(&updated, "market", &[])?;
            assert!(later.ends_with("ensure extra\n"));
        }
        for present in [
            "ENSURE Market",
            "START \"market\" # already",
            "ensure chat;ensure market",
            "ensure [shops]",
            "stop MARKET",
            "\u{feff}ensure market",
        ] {
            assert!(change(present, "market", &["[shops]".into()]).is_err())
        }
        Ok(())
    }
    #[test]
    fn private_preview_stale_guards_and_reopen() -> Result<()> {
        let tmp = tempdir()?;
        let dir = tmp.path().join("resources/[shops]/market");
        let cfg = tmp.path().join("server.cfg");
        fs::create_dir_all(&dir)?;
        let original = "set foo private_value\r\nexec additional.cfg";
        fs::write(&cfg, original)?;
        fs::write(
            dir.join("fxmanifest.lua"),
            "game 'rdr3'\nrdr3_warning 'yes'\ndependency 'oxmysql'",
        )?;
        let digest = release_digest(&dir, &dir)?;
        let plan = startup(&dir, &digest, None)?;
        assert!(!serde_json::to_string(&plan)?.contains("private_value"));
        assert!(plan.includes_other_files);
        assert_eq!(plan.absent_dependencies, ["oxmysql"]);
        fs::write(&cfg, "# someone else edited\n")?;
        assert!(startup(&dir, &digest, Some(&plan.token)).is_err());
        assert_eq!(fs::read_to_string(&cfg)?, "# someone else edited\n");
        fs::write(&cfg, original)?;
        fs::write(dir.join("client.lua"), "print(5)")?;
        assert!(startup(&dir, &digest, Some(&plan.token)).is_err());
        let digest = release_digest(&dir, &dir)?;
        let add = startup(&dir, &digest, None)?;
        startup(&dir, &digest, Some(&add.token))?;
        assert!(startup(&dir, &digest, Some(&add.token)).is_err());
        let remove = startup(&dir, &digest, None)?;
        assert_eq!(remove.action, "remove");
        startup(&dir, &digest, Some(&remove.token))?;
        assert_eq!(&fs::read_to_string(&cfg)?, original);
        Ok(())
    }
}
