use anyhow::{anyhow, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use walkdir::WalkDir;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFileChange {
    pub path: String,
    pub code: String,
    pub staged: bool,
    pub unstaged: bool,
    pub untracked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitCommitItem {
    pub hash: String,
    pub subject: String,
    pub author: String,
    pub relative_date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatusSummary {
    pub is_git_repo: bool,
    pub branch: String,
    pub files: Vec<GitFileChange>,
    pub commits: Vec<GitCommitItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAuditIssue {
    pub severity: String, // "error" | "warning" | "info"
    pub category: String, // "escrow" | "secret" | "manifest" | "hygiene"
    pub message: String,
    pub file_path: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAuditReport {
    pub target_dir: String,
    pub resource_name: String,
    pub score: u32,
    pub file_count: usize,
    pub has_fxmanifest: bool,
    pub has_rdr3_warning: bool,
    pub has_lua54: bool,
    pub has_escrow_ignore: bool,
    pub issues: Vec<ReleaseAuditIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageZipResult {
    pub zip_path: String,
    pub files_included: usize,
    pub size_bytes: u64,
}

fn run_git(cwd: &Path, args: &[&str]) -> Result<(bool, String, String)> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().with_context(|| "git CLI not found on PATH")?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

pub fn git_status(workspace_root: &Path) -> Result<GitStatusSummary> {
    if !workspace_root.is_dir() {
        return Err(anyhow!("Workspace directory does not exist"));
    }
    let (ok, inside, _) = run_git(workspace_root, &["rev-parse", "--is-inside-work-tree"])?;
    if !ok || inside.trim() != "true" {
        return Ok(GitStatusSummary {
            is_git_repo: false,
            branch: String::new(),
            files: Vec::new(),
            commits: Vec::new(),
        });
    }

    let (_, branch_raw, _) = run_git(workspace_root, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let branch = branch_raw.trim().to_string();

    let (_, porcelain, _) = run_git(workspace_root, &["status", "--porcelain=v1", "-uall"])?;
    let mut files = Vec::new();
    for line in porcelain.lines() {
        if line.len() < 4 {
            continue;
        }
        let bytes = line.as_bytes();
        let x = bytes[0] as char;
        let y = bytes[1] as char;
        let path = line[3..].trim().trim_matches('"').to_string();
        let untracked = x == '?' && y == '?';
        let staged = !untracked && x != ' ';
        let unstaged = !untracked && y != ' ';
        let code = format!("{}{}", x, y).trim().to_string();
        files.push(GitFileChange {
            path,
            code,
            staged,
            unstaged,
            untracked,
        });
    }

    let (_, log_raw, _) = run_git(
        workspace_root,
        &["log", "-n", "12", "--pretty=format:%h|%s|%an|%cr"],
    )?;
    let mut commits = Vec::new();
    for line in log_raw.lines() {
        let parts: Vec<&str> = line.splitn(4, '|').collect();
        if parts.len() == 4 {
            commits.push(GitCommitItem {
                hash: parts[0].to_string(),
                subject: parts[1].to_string(),
                author: parts[2].to_string(),
                relative_date: parts[3].to_string(),
            });
        }
    }

    Ok(GitStatusSummary {
        is_git_repo: true,
        branch,
        files,
        commits,
    })
}

pub fn git_diff(workspace_root: &Path, rel_path: Option<&str>) -> Result<String> {
    let mut args = vec!["diff", "HEAD"];
    if let Some(p) = rel_path.filter(|s| !s.is_empty()) {
        args.push("--");
        args.push(p);
    }
    let (ok, out, _) = run_git(workspace_root, &args)?;
    if ok && !out.trim().is_empty() {
        return Ok(out);
    }
    // Fallback for untracked / initial-commit files
    let mut fallback_args = vec!["diff"];
    if let Some(p) = rel_path.filter(|s| !s.is_empty()) {
        fallback_args.push("--");
        fallback_args.push(p);
    }
    let (_, out2, _) = run_git(workspace_root, &fallback_args)?;
    if !out2.trim().is_empty() {
        return Ok(out2);
    }
    if let Some(p) = rel_path.filter(|s| !s.is_empty()) {
        let full = workspace_root.join(p);
        if full.is_file() {
            if let Ok(content) = fs::read_to_string(&full) {
                let preview: String = content
                    .lines()
                    .take(120)
                    .map(|l| format!("+{}", l))
                    .collect::<Vec<_>>()
                    .join("\n");
                return Ok(format!("--- /dev/null\n+++ b/{}\n{}", p, preview));
            }
        }
    }
    Ok(String::from("No diff changes for selection."))
}

pub fn git_stage(workspace_root: &Path, rel_path: &str, unstage: bool) -> Result<String> {
    let (ok, out, err) = if unstage {
        run_git(workspace_root, &["reset", "HEAD", "--", rel_path])?
    } else {
        run_git(workspace_root, &["add", "--", rel_path])?
    };
    if !ok {
        return Err(anyhow!("{}", err.trim()));
    }
    Ok(out)
}

pub fn git_commit(workspace_root: &Path, message: &str) -> Result<String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err(anyhow!("Commit message cannot be empty"));
    }
    let (ok, out, err) = run_git(workspace_root, &["commit", "-m", msg])?;
    if !ok {
        return Err(anyhow!("Git commit failed: {}", err.trim()));
    }
    Ok(out.trim().to_string())
}

// ---------- Git & GitHub setup (init, identity, remote, push / pull) ----------

/// Everything the "Connect to GitHub" checklist needs to show what is done and what is still missing.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GitSetupInfo {
    pub git_installed: bool,
    pub git_version: String,
    pub is_git_repo: bool,
    pub branch: String,
    pub user_name: String,
    pub user_email: String,
    pub remote_url: String,
    pub has_commits: bool,
    pub has_upstream: bool,
    pub ahead: u32,
    pub behind: u32,
}

/// Trimmed stdout of a git command, or an empty string when it fails.
fn git_out(cwd: &Path, args: &[&str]) -> String {
    match run_git(cwd, args) {
        Ok((true, out, _)) => out.trim().to_string(),
        _ => String::new(),
    }
}

/// Like `run_git`, for commands that talk to a remote. Never blocks on a hidden terminal prompt:
/// sign-in is left to the user's own Git credential helper (Git Credential Manager opens its own window),
/// so Scout never sees, asks for, or stores a password or token.
fn run_git_network(cwd: &Path, args: &[&str]) -> Result<(bool, String, String)> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().with_context(|| "git CLI not found on PATH")?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

pub fn git_setup_info(workspace_root: &Path) -> Result<GitSetupInfo> {
    if !workspace_root.is_dir() {
        return Err(anyhow!("Workspace directory does not exist"));
    }
    let mut info = GitSetupInfo::default();

    match run_git(workspace_root, &["--version"]) {
        Ok((true, out, _)) => {
            info.git_installed = true;
            info.git_version = out.trim().trim_start_matches("git version ").to_string();
        }
        _ => return Ok(info),
    }

    info.user_name = git_out(workspace_root, &["config", "user.name"]);
    info.user_email = git_out(workspace_root, &["config", "user.email"]);

    if git_out(workspace_root, &["rev-parse", "--is-inside-work-tree"]) != "true" {
        return Ok(info);
    }
    info.is_git_repo = true;
    info.has_commits = matches!(
        run_git(workspace_root, &["rev-parse", "--verify", "HEAD"]),
        Ok((true, _, _))
    );
    // `symbolic-ref` also works before the first commit, when `rev-parse HEAD` cannot.
    info.branch = git_out(workspace_root, &["symbolic-ref", "--short", "HEAD"]);
    info.remote_url = git_out(workspace_root, &["remote", "get-url", "origin"]);

    let counts = git_out(
        workspace_root,
        &["rev-list", "--left-right", "--count", "@{u}...HEAD"],
    );
    let mut parts = counts.split_whitespace();
    if let (Some(behind), Some(ahead)) = (parts.next(), parts.next()) {
        info.has_upstream = true;
        info.behind = behind.parse().unwrap_or(0);
        info.ahead = ahead.parse().unwrap_or(0);
    }
    Ok(info)
}

pub fn git_init(workspace_root: &Path) -> Result<String> {
    if !workspace_root.is_dir() {
        return Err(anyhow!("Workspace directory does not exist"));
    }
    let (ok, _, _) = run_git(workspace_root, &["init", "-b", "main"])?;
    if !ok {
        // Git older than 2.28 has no `-b`: init, then point HEAD at main.
        let (ok2, _, err2) = run_git(workspace_root, &["init"])?;
        if !ok2 {
            return Err(anyhow!("Could not start a repository here: {}", err2.trim()));
        }
        let _ = run_git(workspace_root, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    }
    Ok("main".to_string())
}

/// Saves the commit author for THIS repository only — the user's machine-wide Git config is left alone.
pub fn git_set_identity(workspace_root: &Path, name: &str, email: &str) -> Result<()> {
    let name = name.trim();
    let email = email.trim();
    let bad = |v: &str| v.is_empty() || v.starts_with('-') || v.chars().any(|c| c.is_control());
    if bad(name) {
        return Err(anyhow!("Enter the name you want on your commits."));
    }
    if bad(email) || !email.contains('@') || email.contains(char::is_whitespace) {
        return Err(anyhow!("Enter a valid email address for your commits."));
    }
    for (key, value) in [("user.name", name), ("user.email", email)] {
        let (ok, _, err) = run_git(workspace_root, &["config", key, value])?;
        if !ok {
            return Err(anyhow!("Could not save {}: {}", key, err.trim()));
        }
    }
    Ok(())
}

/// Accepts `https://…`, `ssh://…`, `git@host:owner/repo`, or the `owner/repo` shorthand (GitHub).
fn normalize_remote_url(raw: &str) -> Result<String> {
    let url = raw.trim();
    let hint = "Use an address like https://github.com/you/your-repo.git — or just you/your-repo.";
    if url.is_empty() {
        return Err(anyhow!("Enter your repository address. {}", hint));
    }
    if url.starts_with('-') || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(anyhow!("That doesn't look like a repository address. {}", hint));
    }
    if url.starts_with("https://") || url.starts_with("ssh://") || url.starts_with("git@") {
        return Ok(url.to_string());
    }
    let shorthand = Regex::new(r"^[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9._-]+$")?;
    if shorthand.is_match(url) {
        return Ok(format!(
            "https://github.com/{}.git",
            url.trim_end_matches(".git")
        ));
    }
    Err(anyhow!("That doesn't look like a repository address. {}", hint))
}

pub fn git_set_remote(workspace_root: &Path, url: &str) -> Result<String> {
    let url = normalize_remote_url(url)?;
    let has_origin = matches!(
        run_git(workspace_root, &["remote", "get-url", "origin"]),
        Ok((true, _, _))
    );
    let (ok, _, err) = if has_origin {
        run_git(workspace_root, &["remote", "set-url", "origin", &url])?
    } else {
        run_git(workspace_root, &["remote", "add", "origin", &url])?
    };
    if !ok {
        return Err(anyhow!("Could not connect the repository: {}", err.trim()));
    }
    Ok(url)
}

/// Turns Git's network errors into something a person can act on.
fn friendly_sync_error(action: &str, stderr: &str) -> anyhow::Error {
    let lower = stderr.to_lowercase();
    if lower.contains("authentication failed")
        || lower.contains("could not read username")
        || lower.contains("terminal prompts disabled")
        || lower.contains("permission denied")
        || lower.contains("403")
    {
        return anyhow!(
            "GitHub needs you to sign in. Git for Windows includes a sign-in helper (Git Credential Manager) — run `git push` once in a terminal, or `gh auth login`, then try again."
        );
    }
    if lower.contains("repository not found") || lower.contains("does not appear to be a git repository") {
        return anyhow!(
            "GitHub couldn't find that repository. Check the address, and that your account has access to it."
        );
    }
    if lower.contains("fetch first") || lower.contains("non-fast-forward") || lower.contains("[rejected]") {
        return anyhow!("GitHub has commits you don't have yet. Pull first, then push again.");
    }
    if lower.contains("not possible to fast-forward") || lower.contains("divergent") {
        return anyhow!(
            "Your commits and GitHub's have gone separate ways. Combine them in a terminal with `git pull --rebase`, then come back."
        );
    }
    if lower.contains("couldn't find remote ref") || lower.contains("could not find remote ref") {
        return anyhow!("GitHub doesn't have this branch yet — push first.");
    }
    if lower.contains("could not resolve host") || lower.contains("unable to access") {
        return anyhow!("Couldn't reach GitHub. Check your internet connection and try again.");
    }
    let last = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("unknown error");
    anyhow!("{} failed: {}", action, last.trim())
}

fn sync_preflight(workspace_root: &Path) -> Result<String> {
    if git_out(workspace_root, &["remote", "get-url", "origin"]).is_empty() {
        return Err(anyhow!("Connect a GitHub repository first."));
    }
    let branch = git_out(workspace_root, &["symbolic-ref", "--short", "HEAD"]);
    if branch.is_empty() {
        return Err(anyhow!("You're not on a branch right now, so there is nothing to sync."));
    }
    Ok(branch)
}

pub fn git_push(workspace_root: &Path) -> Result<String> {
    let branch = sync_preflight(workspace_root)?;
    if !matches!(
        run_git(workspace_root, &["rev-parse", "--verify", "HEAD"]),
        Ok((true, _, _))
    ) {
        return Err(anyhow!("Nothing to push yet — commit your changes first."));
    }
    let (ok, _, err) = run_git_network(workspace_root, &["push", "-u", "origin", &branch])?;
    if !ok {
        return Err(friendly_sync_error("Push", &err));
    }
    Ok(format!("Pushed {} to GitHub", branch))
}

pub fn git_pull(workspace_root: &Path) -> Result<String> {
    let branch = sync_preflight(workspace_root)?;
    let (ok, out, err) =
        run_git_network(workspace_root, &["pull", "--ff-only", "origin", &branch])?;
    if !ok {
        return Err(friendly_sync_error("Pull", &err));
    }
    if out.contains("Already up to date") {
        return Ok("Already up to date".to_string());
    }
    Ok(format!("Pulled the latest {} from GitHub", branch))
}

pub fn audit_release(target_dir: &Path) -> Result<ReleaseAuditReport> {
    if !target_dir.is_dir() {
        return Err(anyhow!("Target directory does not exist"));
    }
    let resource_name = target_dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "resource".into());

    let mut issues = Vec::new();
    let mut score: i32 = 100;
    let mut file_count = 0usize;

    let manifest_path = target_dir.join("fxmanifest.lua");
    let has_fxmanifest = manifest_path.is_file();
    let mut has_rdr3_warning = false;
    let mut has_lua54 = false;
    let mut has_escrow_ignore = false;

    if has_fxmanifest {
        let mtxt = fs::read_to_string(&manifest_path).unwrap_or_default();
        has_rdr3_warning = mtxt.contains("rdr3_warning");
        has_lua54 = mtxt.contains("lua54") && mtxt.contains("yes");
        has_escrow_ignore = mtxt.contains("escrow_ignore");

        if !has_rdr3_warning {
            score -= 20;
            issues.push(ReleaseAuditIssue {
                severity: "error".into(),
                category: "manifest".into(),
                message: "Missing mandatory `rdr3_warning` declaration in fxmanifest.lua".into(),
                file_path: manifest_path.to_string_lossy().to_string(),
                line: 1,
            });
        }
        if !has_lua54 {
            score -= 10;
            issues.push(ReleaseAuditIssue {
                severity: "warning".into(),
                category: "manifest".into(),
                message: "Missing `lua54 'yes'` — required for Cfx Escrow encryption & Lua 5.4 backtick hashes".into(),
                file_path: manifest_path.to_string_lossy().to_string(),
                line: 1,
            });
        }
        if !has_escrow_ignore {
            score -= 8;
            issues.push(ReleaseAuditIssue {
                severity: "info".into(),
                category: "escrow".into(),
                message: "No `escrow_ignore { 'config.lua' }` block found (recommended for Tebex / Keymaster releases)".into(),
                file_path: manifest_path.to_string_lossy().to_string(),
                line: 1,
            });
        } else if target_dir.join("config.lua").is_file() && !mtxt.contains("config.lua") {
            score -= 12;
            issues.push(ReleaseAuditIssue {
                severity: "warning".into(),
                category: "escrow".into(),
                message: "config.lua exists but is not listed inside `escrow_ignore` — buyers won't be able to edit config!".into(),
                file_path: manifest_path.to_string_lossy().to_string(),
                line: 1,
            });
        }
    } else {
        score -= 30;
        issues.push(ReleaseAuditIssue {
            severity: "error".into(),
            category: "manifest".into(),
            message: "No fxmanifest.lua found in selected target folder".into(),
            file_path: target_dir.to_string_lossy().to_string(),
            line: 1,
        });
    }

    let secret_patterns = [
        (
            "Discord webhook URL exposed in code",
            Regex::new(r"https?://(?:ptb\.|canary\.)?discord(?:app)?\.com/api/webhooks/\d+/[\w-]+").unwrap(),
            "error",
            18,
        ),
        (
            "Hardcoded API key / secret token detected",
            Regex::new(r#"(?:sk-[A-Za-z0-9]{20,}|ghp_[A-Za-z0-9]{25,}|AIza[0-9A-Za-z\-_]{30,})"#).unwrap(),
            "error",
            22,
        ),
        (
            "Hardcoded database connection URI with credentials",
            Regex::new(r"mysql://[^:\s]+:[^@\s]+@").unwrap(),
            "error",
            18,
        ),
    ];

    for entry in WalkDir::new(target_dir)
        .max_depth(6)
        .into_iter()
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            !matches!(n.as_ref(), ".git" | "node_modules" | "target" | ".venv")
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        file_count += 1;
        let path = entry.path();
        let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if fname == ".env" || fname.ends_with(".env.local") {
            score -= 20;
            issues.push(ReleaseAuditIssue {
                severity: "error".into(),
                category: "secret".into(),
                message: "Sensitive `.env` file present inside resource folder — will be excluded from zip".into(),
                file_path: path.to_string_lossy().to_string(),
                line: 1,
            });
            continue;
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "lua" | "js" | "ts" | "json" | "cfg" | "sql" | "html") {
            continue;
        }
        if let Ok(text) = fs::read_to_string(path) {
            for (idx, line) in text.lines().enumerate() {
                for (msg, re, sev, penalty) in &secret_patterns {
                    if re.is_match(line) {
                        score -= *penalty;
                        issues.push(ReleaseAuditIssue {
                            severity: (*sev).into(),
                            category: "secret".into(),
                            message: (*msg).into(),
                            file_path: path.to_string_lossy().to_string(),
                            line: idx + 1,
                        });
                    }
                }
            }
        }
    }

    Ok(ReleaseAuditReport {
        target_dir: target_dir.to_string_lossy().to_string(),
        resource_name,
        score: score.clamp(0, 100) as u32,
        file_count,
        has_fxmanifest,
        has_rdr3_warning,
        has_lua54,
        has_escrow_ignore,
        issues,
    })
}

pub fn package_resource_zip(target_dir: &Path, out_zip_path: Option<&Path>) -> Result<PackageZipResult> {
    if !target_dir.is_dir() {
        return Err(anyhow!("Target directory does not exist"));
    }
    let res_name = target_dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "scout_resource".into());

    let dist_dir = target_dir
        .parent()
        .unwrap_or(target_dir)
        .join("_scout_releases");
    fs::create_dir_all(&dist_dir)?;

    let stamp = chrono::Local::now().format("%Y%m%d-%H%M");
    let final_zip: PathBuf = out_zip_path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| dist_dir.join(format!("{}-release-{}.zip", res_name, stamp)));

    let stage_root = std::env::temp_dir().join(format!("scout_stage_{}", chrono::Utc::now().timestamp_millis()));
    let stage_res = stage_root.join(&res_name);
    fs::create_dir_all(&stage_res)?;

    let mut included = 0usize;
    for entry in WalkDir::new(target_dir)
        .into_iter()
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            !matches!(
                n.as_ref(),
                ".git" | "node_modules" | "target" | ".venv" | "_scout_releases" | ".DS_Store"
            ) && !n.ends_with(".env")
                && !n.ends_with(".bak")
                && !n.ends_with(".log")
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry.path().strip_prefix(target_dir)?;
        let dest = stage_res.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(entry.path(), &dest)?;
        included += 1;
    }

    if final_zip.exists() {
        let _ = fs::remove_file(&final_zip);
    }

    #[cfg(target_os = "windows")]
    {
        let ps_cmd = format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            stage_res.to_string_lossy().replace('\'', "''"),
            final_zip.to_string_lossy().replace('\'', "''")
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let out = cmd.output()?;
        let _ = fs::remove_dir_all(&stage_root);
        if !out.status.success() {
            return Err(anyhow!(
                "Zip creation failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let out = Command::new("zip")
            .args(["-r", &final_zip.to_string_lossy(), &res_name])
            .current_dir(&stage_root)
            .output()?;
        let _ = fs::remove_dir_all(&stage_root);
        if !out.status.success() {
            return Err(anyhow!("zip CLI failed"));
        }
    }

    let size_bytes = fs::metadata(&final_zip).map(|m| m.len()).unwrap_or(0);
    Ok(PackageZipResult {
        zip_path: final_zip.to_string_lossy().to_string(),
        files_included: included,
        size_bytes,
    })
}
