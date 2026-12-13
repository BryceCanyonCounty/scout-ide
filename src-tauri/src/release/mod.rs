pub mod startup;
pub mod practice;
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
    pub digest: String,
    pub dependencies: Vec<String>,
    pub migrations: Vec<String>,
    pub included:Vec<String>,
    pub excluded:Vec<String>,
    pub version:String,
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
    pub digest: String,
    pub archive_sha256: String,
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
    /// Parsed from `origin`. Empty when there is no `origin` or its address has no owner/repo.
    pub remote_host: String,
    pub remote_owner: String,
    pub remote_repo: String,
    /// `origin` names a real repository (host, owner and repo all present).
    pub remote_usable: bool,
    /// `origin` belongs to someone else (a known framework/Cfx org, or none of the recent commits are the user's).
    pub remote_looks_foreign: bool,
    /// How many of the last 200 commits on HEAD were authored with the configured `user.email`.
    pub own_commit_count: u32,
    /// The open folder is the top of its repository (not a subfolder of someone else's).
    pub workspace_is_repo_root: bool,
    /// Top folder of the repository that holds the open folder's PARENT, if any (the server repo around a script).
    pub enclosing_repo: String,
    /// That enclosing repository already ignores the open folder.
    pub enclosing_repo_ignores: bool,
    /// "owner/repo" of a remote named `upstream`, kept after "Make It Your Own".
    pub kept_upstream: String,
}

/// Owners whose repositories people clone as a starting point but can never push to.
const KNOWN_UPSTREAM_OWNERS: &[&str] = &[
    "citizenfx",
    "vorpcore",
    "featherframework",
    "rexshack-redm",
    "qbcore-framework",
    "overextended",
];

const FOREIGN_LOG_DEPTH: &str = "200";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteParts {
    pub host: String,
    pub owner: String,
    pub repo: String,
}

/// Splits a Git remote address into host / owner / repo. Handles `https://`, `http://`, `ssh://`,
/// `git://`, scp-style `git@host:owner/repo`, user/password and port parts, GitHub Enterprise hosts,
/// nested groups (owner = everything before the last segment) and a missing `.git`.
/// Local paths (`C:\…`, `/srv/…`, `file://…`) return `None`.
pub fn parse_remote_url(raw: &str) -> Option<RemoteParts> {
    let url = raw.trim();
    if url.is_empty() {
        return None;
    }
    let (authority, path) = if let Some(idx) = url.find("://") {
        let scheme = url[..idx].to_ascii_lowercase();
        if !matches!(scheme.as_str(), "https" | "http" | "ssh" | "git" | "git+ssh" | "ssh+git") {
            return None;
        }
        let rest = &url[idx + 3..];
        match rest.find('/') {
            Some(slash) => (&rest[..slash], &rest[slash + 1..]),
            None => (rest, ""),
        }
    } else {
        // scp-like `[user@]host:path`. A single letter before ':' is a Windows drive, and a slash
        // before the colon means a local path.
        let colon = url.find(':')?;
        let host_part = &url[..colon];
        if host_part.contains('/') || host_part.contains('\\') {
            return None;
        }
        if host_part.len() == 1 && host_part.chars().all(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        (host_part, &url[colon + 1..])
    };
    // Drop `user[:password]@` and `:port`.
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<&str> = path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() < 2 {
        return Some(RemoteParts { host, ..Default::default() });
    }
    let last = segments[segments.len() - 1];
    let repo = last.strip_suffix(".git").unwrap_or(last).to_string();
    let owner = segments[..segments.len() - 1].join("/");
    if repo.is_empty() {
        return Some(RemoteParts { host, ..Default::default() });
    }
    Some(RemoteParts { host, owner, repo })
}

fn is_known_upstream_owner(owner: &str) -> bool {
    let first = owner.split('/').next().unwrap_or("").to_ascii_lowercase();
    KNOWN_UPSTREAM_OWNERS.contains(&first.as_str())
}

/// "owner/repo" of a remote, or an empty string.
fn remote_short(cwd: &Path, name: &str) -> String {
    let url = git_out(cwd, &["remote", "get-url", name]);
    match parse_remote_url(&url) {
        Some(p) if !p.owner.is_empty() => format!("{}/{}", p.owner, p.repo),
        _ => String::new(),
    }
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
    info.workspace_is_repo_root = git_out(workspace_root, &["rev-parse", "--show-prefix"]).is_empty();
    info.kept_upstream = remote_short(workspace_root, "upstream");

    // Only a branch that tracks `origin` counts as synced: after "Make It Your Own" the branch still
    // tracks their repository (now `upstream`), which Scout never pushes to.
    let tracking = git_out(
        workspace_root,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    );
    if tracking.starts_with("origin/") {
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
    }

    if info.has_commits {
        let emails = git_out(
            workspace_root,
            &["log", "-n", FOREIGN_LOG_DEPTH, "--format=%ae", "HEAD"],
        );
        let mine = info.user_email.trim().to_ascii_lowercase();
        if !mine.is_empty() {
            info.own_commit_count = emails
                .lines()
                .filter(|l| l.trim().to_ascii_lowercase() == mine)
                .count() as u32;
        }
    }

    if let Some(parts) = parse_remote_url(&info.remote_url) {
        info.remote_usable = !parts.owner.is_empty() && !parts.repo.is_empty();
        let known = is_known_upstream_owner(&parts.owner);
        // With no email configured there is nothing to compare against, so only the owner rule applies.
        let none_mine = info.has_commits && !info.user_email.trim().is_empty() && info.own_commit_count == 0;
        // After "Make It Your Own" the copied project is kept as `upstream` and `origin` is the
        // user's own repository: no commits of theirs yet does not make it someone else's.
        let made_own = !info.kept_upstream.is_empty()
            && !info.kept_upstream.eq_ignore_ascii_case(&format!("{}/{}", parts.owner, parts.repo));
        info.remote_looks_foreign = known || (none_mine && !made_own);
        info.remote_host = parts.host;
        info.remote_owner = parts.owner;
        info.remote_repo = parts.repo;
    }

    if let Some(parent) = workspace_root.parent().filter(|p| p.is_dir()) {
        if git_out(parent, &["rev-parse", "--is-inside-work-tree"]) == "true" {
            info.enclosing_repo = git_out(parent, &["rev-parse", "--show-toplevel"]);
            if let Some(name) = workspace_root.file_name().and_then(|n| n.to_str()) {
                info.enclosing_repo_ignores = parent_ignores(parent, name);
            }
        }
    }
    Ok(info)
}

/// Whether the repository around `parent` ignores its child folder `name`.
fn parent_ignores(parent: &Path, name: &str) -> bool {
    let child = format!("{}/", name);
    matches!(
        run_git(parent, &["check-ignore", "-q", "--no-index", "--", &child]),
        Ok((true, _, _))
    )
}

/// Sets `origin` aside as `upstream` (or `upstream-2`, … when that name is taken) so the folder can be
/// connected to the user's own repository. Their history and their address stay, so updates can still
/// be pulled from them. Nothing is deleted. Returns the name the old `origin` now has.
pub fn git_make_own(workspace_root: &Path) -> Result<String> {
    if !workspace_root.is_dir() {
        return Err(anyhow!("Could not find this folder."));
    }
    if git_out(workspace_root, &["rev-parse", "--is-inside-work-tree"]) != "true" {
        return Err(anyhow!("Could not make this your own: Git isn't tracking this folder yet."));
    }
    let remotes: Vec<String> = git_out(workspace_root, &["remote"])
        .lines()
        .map(|l| l.trim().to_string())
        .collect();
    if !remotes.iter().any(|r| r == "origin") {
        return Err(anyhow!(
            "Could not make this your own: it isn't connected to anyone else's repository."
        ));
    }
    let new_name = std::iter::once("upstream".to_string())
        .chain((2..100).map(|n| format!("upstream-{}", n)))
        .find(|candidate| !remotes.iter().any(|r| r == candidate))
        .ok_or_else(|| anyhow!("Could not make this your own: too many saved repositories."))?;
    let (ok, _, err) = run_git(workspace_root, &["remote", "rename", "origin", &new_name])?;
    if !ok {
        return Err(anyhow!("Could not set their repository aside: {}", err.trim()));
    }
    Ok(new_name)
}

/// Escapes a path for a `.gitignore` line: `[`, `]`, `*`, `?`, `!`, `#` and `\` are pattern syntax.
fn escape_gitignore(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    for c in path.chars() {
        if matches!(c, '[' | ']' | '*' | '?' | '!' | '#' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Adds one line to the `.gitignore` of the repository around `folder`'s parent so that repository
/// stops tracking `folder` (which has, or is about to get, its own history). Only appends; never
/// removes anything. Returns a sentence for the user.
pub fn git_ignore_in_parent_repo(folder: &Path) -> Result<String> {
    let name = folder
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Could not read the folder name."))?;
    let parent = folder
        .parent()
        .filter(|p| p.is_dir())
        .ok_or_else(|| anyhow!("Could not find the folder around {}.", name))?;
    if git_out(parent, &["rev-parse", "--is-inside-work-tree"]) != "true" {
        return Err(anyhow!("Could not find a repository around {}.", name));
    }
    if parent_ignores(parent, name) {
        return Ok(format!("Your server's repository already leaves {} out.", name));
    }
    let prefix = git_out(parent, &["rev-parse", "--show-prefix"]);
    let cdup = git_out(parent, &["rev-parse", "--show-cdup"]);
    let entry = format!("/{}/", escape_gitignore(&format!("{}{}", prefix, name)));
    let gitignore = parent.join(&cdup).join(".gitignore");

    let existing = fs::read_to_string(&gitignore).unwrap_or_default();
    if !existing.lines().any(|l| l.trim_end() == entry) {
        let newline = if existing.contains("\r\n") { "\r\n" } else { "\n" };
        let mut text = existing.clone();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(newline);
        }
        text.push_str(&entry);
        text.push_str(newline);
        fs::write(&gitignore, text)
            .with_context(|| format!("Could not update {}", gitignore.display()))?;
    }
    let already_tracked = !git_out(parent, &["ls-files", "--", name]).is_empty();
    Ok(if already_tracked {
        format!(
            "Your server's repository now leaves {} out. Files it saved before stay in its history.",
            name
        )
    } else {
        format!("Your server's repository now leaves {} out.", name)
    })
}

/// One script (resource) inside the open folder, and whether it already has its own repository.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScriptRepoInfo {
    pub name: String,
    pub path: String,
    /// Relative to the open folder with forward slashes; empty for the open folder itself.
    pub rel_path: String,
    pub is_workspace_root: bool,
    pub has_own_repo: bool,
    pub remote_owner: String,
    pub remote_repo: String,
    /// The open folder's repository still tracks this script even though it has its own history.
    pub parent_tracks: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScriptRepoList {
    pub workspace_is_repo: bool,
    pub scripts: Vec<ScriptRepoInfo>,
}

const SCRIPT_SCAN_DEPTH: usize = 6;

fn is_script_dir(dir: &Path) -> bool {
    dir.join("fxmanifest.lua").is_file() || dir.join("__resource.lua").is_file()
}

fn skip_scan_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with('.') || matches!(lower.as_str(), "node_modules" | "stream" | "cache")
}

/// Script folders under `root` (folders with `fxmanifest.lua` or `__resource.lua`), down to
/// `SCRIPT_SCAN_DEPTH` levels. `[category]` folders are walked through but never listed. A script's
/// own subfolders are not searched; the root itself is listed when it is a script too.
fn find_script_dirs(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > SCRIPT_SCAN_DEPTH {
            return;
        }
        let Ok(read) = fs::read_dir(dir) else { return };
        let mut children: Vec<PathBuf> = read
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter(|e| !skip_scan_dir(&e.file_name().to_string_lossy()))
            .map(|e| e.path())
            .collect();
        children.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        for child in children {
            if is_script_dir(&child) {
                out.push(child);
            } else {
                walk(&child, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    if is_script_dir(root) {
        out.push(root.to_path_buf());
    }
    walk(root, 1, &mut out);
    out
}

pub fn git_list_scripts(workspace_root: &Path) -> Result<ScriptRepoList> {
    if !workspace_root.is_dir() {
        return Err(anyhow!("Could not find this folder."));
    }
    let workspace_is_repo =
        git_out(workspace_root, &["rev-parse", "--is-inside-work-tree"]) == "true";
    let mut list = ScriptRepoList { workspace_is_repo, scripts: Vec::new() };
    let mut own_repo_rels: Vec<String> = Vec::new();

    for dir in find_script_dirs(workspace_root) {
        let is_root = dir == workspace_root;
        let rel_path = dir
            .strip_prefix(workspace_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut item = ScriptRepoInfo {
            name,
            path: dir.to_string_lossy().to_string(),
            rel_path: rel_path.clone(),
            is_workspace_root: is_root,
            ..Default::default()
        };
        if !is_root && dir.join(".git").exists() {
            item.has_own_repo = true;
            // `--git-dir` stops Git from walking up into the server's repository when this one is broken.
            let url = git_out(&dir, &["--git-dir", ".git", "remote", "get-url", "origin"]);
            if let Some(parts) = parse_remote_url(&url) {
                item.remote_owner = parts.owner;
                item.remote_repo = parts.repo;
            }
            own_repo_rels.push(rel_path);
        }
        list.scripts.push(item);
    }

    if workspace_is_repo && !own_repo_rels.is_empty() {
        // One call for all of them: prints the ones that are ignored.
        let mut args: Vec<String> = vec![
            "-c".into(),
            "core.quotePath=false".into(),
            "check-ignore".into(),
            "--no-index".into(),
            "--".into(),
        ];
        args.extend(own_repo_rels.iter().map(|r| format!("{}/", r)));
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let ignored: Vec<String> = match run_git(workspace_root, &arg_refs) {
            Ok((_, out, _)) => out
                .lines()
                .map(|l| l.trim().trim_end_matches('/').to_string())
                .collect(),
            Err(_) => Vec::new(),
        };
        for item in list.scripts.iter_mut().filter(|s| s.has_own_repo) {
            item.parent_tracks = !ignored.iter().any(|i| i == &item.rel_path);
        }
    }
    Ok(list)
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

/// Hash names, sizes and bytes in a stable order. A folder rename, membership change,
/// or same-size edit must not reuse a previous package check.
fn release_digest(target: &Path, content: &Path) -> Result<String> {
    use sha2::{Digest,Sha256};
    use std::io::Read;
    let mut hasher=Sha256::new();
    hasher.update(b"scout-release-v1\0");
    hasher.update(target.canonicalize()?.to_string_lossy().as_bytes());
    let mut paths=Vec::new();
    for entry in WalkDir::new(content).into_iter().filter_entry(|e|!is_excluded_release_entry(e)){
        let entry=entry?;
        if entry.file_type().is_file(){paths.push(entry.into_path());}
    }
    paths.sort();
    let mut bytes=[0;65536];
    for absolute in paths {
        let name=absolute.strip_prefix(content)?.to_string_lossy().replace('\\',"/");
        hasher.update((name.len() as u64).to_le_bytes());
        hasher.update(name.as_bytes());
        let mut f=fs::File::open(absolute)?;
        hasher.update(f.metadata()?.len().to_le_bytes());
        loop {
            let n=f.read(&mut bytes)?;
            if n==0 {break}
            hasher.update(&bytes[..n]);
        }
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub fn audit_release(target_dir: &Path) -> Result<ReleaseAuditReport> {
    if !target_dir.is_dir() {
        return Err(anyhow!("Target directory does not exist"));
    }
    let resource_name = target_dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "resource".into());

    let digest = release_digest(target_dir,target_dir)?;
    let mut dependencies=std::collections::BTreeSet::new();
    let mut issues = Vec::new();
    let mut score: i32 = 100;
    let mut included=Vec::new();
    let mut excluded=Vec::new();

    let manifest_path = target_dir.join("fxmanifest.lua");
    let has_fxmanifest = manifest_path.is_file();
    let mut has_rdr3_warning = false;
    let mut has_lua54 = false;
    let mut has_escrow_ignore = false;

    if has_fxmanifest {
        let mtxt = fs::read_to_string(&manifest_path).unwrap_or_default();
        let dep=Regex::new(r#"(?m)^\s*dependency\s*\(?\s*['"]([^'"]+)['"]|['"]@([^/'"]+)/"#)?;
        for caps in dep.captures_iter(&mtxt){
            if let Some(value)=caps.get(1).or_else(||caps.get(2)){dependencies.insert(value.as_str().to_owned());}
        }
        let quoted=Regex::new(r#"['"]([^'"]+)['"]"#)?;
        for group in Regex::new(r#"(?ms)^\s*dependencies\s*\{([^}]*)\}"#)?.captures_iter(&mtxt) {
            for caps in quoted.captures_iter(&group[1]){dependencies.insert(caps[1].to_owned());}
        }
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

    // Same exclusion rule as the packager (`is_excluded_from_release`): folders that never ship are
    // not scanned, and a file is only reported as "excluded from zip" when the packager really skips it.
    for entry in WalkDir::new(target_dir)
        .into_iter()
        .filter_entry(|e| {
            if e.file_type().is_dir() && is_excluded_release_entry(e) {
                if let Ok(rel)=e.path().strip_prefix(target_dir){excluded.push(rel.to_string_lossy().replace('\\',"/")+"/")}
                return false;
            }
            true
        })
        .collect::<Result<Vec<_>,_>>()?
    {
        let path = entry.path();
        let rel=path.strip_prefix(target_dir)?.to_string_lossy().replace('\\',"/");
        if entry.file_type().is_dir(){continue}
        if !entry.file_type().is_file()||is_excluded_release_entry(&entry) {
            excluded.push(rel);
            if is_env_file_name(&entry.file_name().to_string_lossy()) {
                // Left out of the zip, so the release is safe: worth knowing, not a fault.
                issues.push(ReleaseAuditIssue {
                    severity: "info".into(),
                    category: "secret".into(),
                    message: "Settings file that can hold passwords or keys. It is left out of the zip.".into(),
                    file_path: path.to_string_lossy().to_string(),
                    line: 1,
                });
            }
            continue;
        }
        included.push(rel);
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "lua" | "js" | "ts" | "json" | "cfg" | "sql" | "html") {
            continue;
        }
        if let Ok(text) = fs::read_to_string(path) {
            if crate::hmr::live::has_probe(text.as_bytes()) {
                score -= 100;
                issues.push(ReleaseAuditIssue {
                    severity:"error".into(), category:"debug".into(),
                    message:"Temporary debugger code is present. Detach and restore the original file before shipping.".into(),
                    file_path:path.to_string_lossy().into_owned(),line:1,
                });
            }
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

    let mut migrations:Vec<_>=collect_release_files(target_dir).into_iter()
        .filter(|p|p.extension().is_some_and(|e|e.eq_ignore_ascii_case("sql")))
        .map(|p|p.to_string_lossy().replace('\\',"/")).collect();
    migrations.sort();
    anyhow::ensure!(digest==release_digest(target_dir,target_dir)?,"Files changed during the check. Run the check again.");
    included.sort(); excluded.sort();
    let file_count=included.len();
    Ok(ReleaseAuditReport {
        included,excluded,version:env!("CARGO_PKG_VERSION").to_owned(),
        digest, dependencies:dependencies.into_iter().collect(), migrations,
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

/// Folders and files with these exact names (any letter case) never go into a release zip:
/// version control, AI assistant data (`.scout` holds chat transcripts and memory), dependency and
/// build folders, earlier release output, and OS clutter.
const RELEASE_EXCLUDED_NAMES: &[&str] = &[
    ".git",
    ".scout",
    ".agents",
    "server.cfg",
    "secrets.cfg",
    ".codex",
    ".claude",
    "node_modules",
    "target",
    ".venv",
    "_scout_releases",
    ".ds_store",
];

/// Environment / secrets files: `.env`, `.env.<anything>` (`.env.local`, `.env.production`, …),
/// `<name>.env` and `<name>.env.local`.
fn is_env_file_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == ".env" || n.starts_with(".env.") || n.ends_with(".env") || n.ends_with(".env.local")
}

/// THE rule for what stays out of a release zip, by file or folder name. The pre-release audit and
/// the packager both use it, so what the audit says is excluded is exactly what the zip leaves out.
fn is_excluded_from_release(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    RELEASE_EXCLUDED_NAMES.contains(&n.as_str())
        || is_env_file_name(&n)
        || n.ends_with(".pem")
        || n.ends_with(".key")
        || n.ends_with(".bak")
        || n.ends_with(".log")
}

/// `is_excluded_from_release` for a directory-walk entry. The folder being packaged itself
/// (depth 0) is never excluded, whatever it is called.
fn is_excluded_release_entry(entry: &walkdir::DirEntry) -> bool {
    entry.depth() > 0 && is_excluded_from_release(&entry.file_name().to_string_lossy())
}

/// Every file under `target_dir` that goes into the release zip, as paths relative to `target_dir`.
/// An excluded folder is skipped together with everything inside it.
fn collect_release_files(target_dir: &Path) -> Vec<PathBuf> {
    WalkDir::new(target_dir)
        .into_iter()
        .filter_entry(|e| !is_excluded_release_entry(e))
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.path().strip_prefix(target_dir).ok().map(Path::to_path_buf))
        .collect()
}

/// Copies the release files into `stage_res` (the folder that gets zipped), keeping their relative
/// paths. Returns how many files were copied.
fn stage_release_files(target_dir: &Path, stage_res: &Path) -> Result<usize> {
    let mut included = 0usize;
    for rel in collect_release_files(target_dir) {
        let dest = stage_res.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(target_dir.join(&rel), &dest)?;
        // Check the bytes we actually copied in case a reload raced packaging.
        if rel.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("lua")) {
            use std::io::Read;
            let mut prefix=[0;48];
            let n=fs::File::open(&dest)?.read(&mut prefix)?;
            anyhow::ensure!(!crate::hmr::live::has_probe(&prefix[..n]),"{} contains a live debugger probe. Detach and retry.",rel.display());
        }
        included += 1;
    }
    Ok(included)
}

#[cfg(test)]
fn package_resource_zip(target_dir:&Path, out_zip_path:Option<&Path>)->Result<PackageZipResult>{
    package_checked(target_dir,out_zip_path,&release_digest(target_dir,target_dir)?)
}

pub fn package_checked(target_dir: &Path, out_zip_path: Option<&Path>, expected:&str) -> Result<PackageZipResult> {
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

    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let final_zip = out_zip_path.map(Path::to_path_buf)
        .unwrap_or_else(|| dist_dir.join(format!("{}-release-{}.zip", res_name, stamp)));
    let stage_root = tempfile::tempdir()?;
    let stage_res = stage_root.path().join(&res_name);
    fs::create_dir(&stage_res)?;
    let included = stage_release_files(target_dir, &stage_res)?;
    let digest = release_digest(target_dir,&stage_res)?;
    anyhow::ensure!(digest == expected && release_digest(target_dir,target_dir)? == digest,
        "The selected files changed since the package check. Check this resource again.");
    let mut tmp = tempfile::NamedTempFile::new_in(final_zip.parent().context("Missing output folder")?)?;
    {
        let mut writer = zip::ZipWriter::new(tmp.as_file_mut());
        let mut paths = collect_release_files(&stage_res);
        paths.sort();
        anyhow::ensure!(paths.len()==included,"Staged files changed");
        for path in paths {
            let mut f=fs::File::open(stage_res.join(&path))?;
            let opts=zip::write::SimpleFileOptions::default().large_file(f.metadata()?.len()>=u32::MAX as u64);
            writer.start_file(format!("{}/{}",res_name,path.to_string_lossy().replace('\\',"/")),opts)?;
            std::io::copy(&mut f,&mut writer)?;
        }
        writer.finish()?;
    }
    let size_bytes=tmp.as_file().metadata()?.len();
    use sha2::{Digest,Sha256};
    let mut hash=Sha256::new();
    let mut file=tmp.reopen()?;
    let mut block=[0;65536];
    loop {
        let n=std::io::Read::read(&mut file,&mut block)?;
        if n==0 {break;}
        hash.update(&block[..n]);
    }
    drop(file);
    let archive_sha256=hash.finalize().iter().map(|b|format!("{b:02x}")).collect();
    tmp.persist_noclobber(&final_zip).context("Could not create a new zip. Check that the destination is writable and the name is unused.")?;
    Ok(PackageZipResult {
        digest, archive_sha256,
        zip_path:final_zip.to_string_lossy().to_string(), files_included:included, size_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// A unique folder under the system temp dir, removed again when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "scout_release_test_{}_{}_{}",
                tag,
                std::process::id(),
                nanos
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// Files that belong in a release.
    const SHIPPED: &[&str] = &[
        "fxmanifest.lua",
        "config.lua",
        "client/main.lua",
        "client/env.lua",
        "server/main.lua",
        "server/environment.lua",
        "html/index.html",
        "html/logo.png",
    ];

    /// Files that must never be packaged.
    const PRIVATE: &[&str] = &[
        ".git/config",
        ".git/objects/ab/cdef",
        ".scout/sessions/2026-12-09.jsonl",
        ".scout/memory/MEMORY.md",
        ".scout/skills/my-skill/SKILL.md",
        ".agents/skills/other/SKILL.md",
        ".claude/settings.local.json",
        "node_modules/left-pad/index.js",
        "html/node_modules/vue/index.js",
        ".env",
        ".env.local",
        ".env.production",
        ".env.example",
        "server/.env",
        "server/.env.local",
        "server/prod.env",
        "server/db.env.local",
        "html/.ENV",
        "html/.Env.Staging",
        "debug.log",
        "client/main.lua.bak",
        ".DS_Store",
        "_scout_releases/old-release.zip",
        "target/debug/build.txt",
        ".venv/pyvenv.cfg",
    ];

    fn build_resource(parent: &Path, name: &str) -> PathBuf {
        let root = parent.join(name);
        for rel in SHIPPED {
            write(&root, rel, "-- shipped\n");
        }
        for rel in PRIVATE {
            write(&root, rel, "private\n");
        }
        write(
            &root,
            "fxmanifest.lua",
            "fx_version 'cerulean'\ngame 'rdr3'\nrdr3_warning 'x'\nlua54 'yes'\n",
        );
        root
    }

    fn slashed(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    fn as_set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn files_under(root: &Path) -> BTreeSet<String> {
        WalkDir::new(root)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .map(|e| slashed(e.path().strip_prefix(root).unwrap()))
            .collect()
    }

    #[test]
    fn exclusion_rule_covers_private_folders_and_every_env_file() {
        for name in [
            ".git", ".scout", ".agents", ".claude", "node_modules", "target", ".venv",
            "_scout_releases", ".DS_Store", ".env", ".env.local", ".env.production",
            ".env.development.local", ".ENV", ".Env.Local", "prod.env", "db.env.local",
            "server.log", "main.lua.bak", ".Scout", ".GIT",
        ] {
            assert!(is_excluded_from_release(name), "{name} should be excluded");
        }
        for name in [
            "fxmanifest.lua", "config.lua", "env.lua", "environment.lua", ".envrc", "envs",
            "scout", "agents", "claude.lua", "git", ".gitignore", "logs", "catalog", "main.lua",
            "index.html", "stream",
        ] {
            assert!(!is_excluded_from_release(name), "{name} should be packaged");
        }
    }

    #[test]
    fn packaged_file_list_leaves_out_everything_private() {
        let tmp = TempDir::new("list");
        let root = build_resource(&tmp.0, "my_resource");

        let listed: BTreeSet<String> = collect_release_files(&root).iter().map(|p| slashed(p)).collect();

        for rel in PRIVATE {
            assert!(!listed.contains(*rel), "{rel} must not be packaged");
        }
        assert_eq!(listed, as_set(SHIPPED));
    }

    #[test]
    fn debug_sources_never_ship() {
        let root=tempfile::tempdir().unwrap();
        let stage=tempfile::tempdir().unwrap();
        fs::write(root.path().join("live.lua"),"local __scout_live_point=function() end").unwrap();
        assert!(stage_release_files(root.path(),stage.path()).is_err());
        assert!(audit_release(root.path()).unwrap().issues.iter().any(|i|i.category=="debug"));
    }

    #[test]
    fn staged_copy_contains_only_the_release_files() {
        let tmp = TempDir::new("stage");
        let root = build_resource(&tmp.0, "my_resource");
        let stage = tmp.0.join("stage").join("my_resource");
        fs::create_dir_all(&stage).unwrap();

        let copied = stage_release_files(&root, &stage).unwrap();

        assert_eq!(copied, SHIPPED.len());
        assert_eq!(files_under(&stage), as_set(SHIPPED));
        assert!(!stage.join(".scout").exists());
        assert!(!stage.join(".agents").exists());
        assert!(!stage.join(".env.local").exists());
        assert!(!stage.join(".env.production").exists());
    }

    #[test]
    fn audit_reaches_every_packaged_depth() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "fxmanifest.lua", "game 'rdr3'");
        write(tmp.path(), "a/b/c/d/e/f/example.lua", "print('nested')");
        let file_count = audit_release(tmp.path()).unwrap().file_count;
        assert_eq!(file_count, 2);
        assert_eq!(file_count, collect_release_files(tmp.path()).len());
    }

    #[test]
    fn audit_and_packager_agree_on_what_is_excluded() {
        let tmp = TempDir::new("audit");
        let root = build_resource(&tmp.0, "my_resource");
        // A secret in a file that ships must still be reported; the same secret inside a folder
        // that never ships is not the release's problem.
        let webhook = "local hook = 'https://discord.com/api/webhooks/123456/abc-DEF_ghi'\n";
        write(&root, "server/main.lua", webhook);
        write(&root, ".scout/notes.lua", webhook);

        let report = audit_release(&root).unwrap();
        let packaged: BTreeSet<String> = collect_release_files(&root).iter().map(|p| slashed(p)).collect();

        let promised_excluded: BTreeSet<String> = report
            .issues
            .iter()
            .filter(|i| i.category == "secret" && i.message.contains("left out of the zip"))
            .map(|i| slashed(Path::new(&i.file_path).strip_prefix(&root).unwrap()))
            .collect();

        // Everything the audit says is excluded really is.
        for rel in &promised_excluded {
            assert!(!packaged.contains(rel), "audit says {rel} is excluded but it is packaged");
        }
        // Every env file that is left out is reported.
        assert_eq!(
            promised_excluded,
            as_set(&[
                ".env",
                ".env.local",
                ".env.production",
                ".env.example",
                "server/.env",
                "server/.env.local",
                "server/prod.env",
                "server/db.env.local",
                "html/.ENV",
                "html/.Env.Staging",
            ])
        );

        let webhook_hits: Vec<String> = report
            .issues
            .iter()
            .filter(|i| i.message.contains("Discord webhook"))
            .map(|i| slashed(Path::new(&i.file_path).strip_prefix(&root).unwrap()))
            .collect();
        assert_eq!(webhook_hits, vec!["server/main.lua"]);
    }

    #[test]
    fn a_resource_folder_with_an_excluded_name_is_still_packaged() {
        let tmp = TempDir::new("rootname");
        let root = tmp.0.join("target");
        write(&root, "fxmanifest.lua", "fx_version 'cerulean'\n");
        write(&root, "client/main.lua", "print('hi')\n");
        write(&root, ".env.local", "SECRET=1\n");

        let listed: BTreeSet<String> = collect_release_files(&root).iter().map(|p| slashed(p)).collect();
        assert_eq!(listed, as_set(&["fxmanifest.lua", "client/main.lua"]));
    }

    #[test]
    fn archive_requires_the_checked_resource_and_same_bytes() {
        let tmp = TempDir::new("checked");
        let a=build_resource(&tmp.0,"one");
        let b=build_resource(&tmp.0,"two");
        let proof=audit_release(&a).unwrap().digest;
        let out=tmp.0.join("new.zip");
        assert!(package_checked(&b,Some(&out),&proof).is_err());
        fs::write(a.join("client.lua"),"changed").unwrap();
        assert!(package_checked(&a,Some(&out),&proof).is_err());
        assert!(!out.exists());
        let proof=audit_release(&a).unwrap().digest;
        let archived=package_checked(&a,Some(&out),&proof).unwrap();
        assert_eq!(archived.digest,proof);
        assert_eq!(archived.archive_sha256.len(),64);
        assert!(package_checked(&a,Some(&out),&proof).is_err());
    }

    /// End to end on Windows: build the real zip and read its entry names back.
    #[cfg(target_os = "windows")]
    #[test]
    fn real_release_zip_contains_no_private_files() {
        let tmp = TempDir::new("zip");
        let root = build_resource(&tmp.0, "my_resource");
        let zip_path = tmp.0.join("out").join("my_resource.zip");
        fs::create_dir_all(zip_path.parent().unwrap()).unwrap();

        let result = package_resource_zip(&root, Some(&zip_path)).unwrap();
        assert_eq!(result.files_included, SHIPPED.len());

        let archive = zip::ZipArchive::new(fs::File::open(&zip_path).unwrap()).unwrap();
        let entries: BTreeSet<String> = archive
            .file_names()
            .map(|n| n.expect("readable zip entry name").replace('\\', "/"))
            .filter(|n| !n.ends_with('/'))
            .collect();

        let expected: BTreeSet<String> = SHIPPED.iter().map(|rel| format!("my_resource/{}", rel)).collect();
        assert_eq!(entries, expected);
    }

    // ---------- "Make it your own" / one repository per script ----------

    fn parts(host: &str, owner: &str, repo: &str) -> Option<RemoteParts> {
        Some(RemoteParts { host: host.into(), owner: owner.into(), repo: repo.into() })
    }

    #[test]
    fn remote_urls_parse_into_host_owner_and_repo() {
        let cfx = parts("github.com", "citizenfx", "cfx-server-data");
        assert_eq!(parse_remote_url("https://github.com/citizenfx/cfx-server-data.git"), cfx);
        assert_eq!(parse_remote_url("https://github.com/citizenfx/cfx-server-data"), cfx);
        assert_eq!(parse_remote_url("https://github.com/citizenfx/cfx-server-data/"), cfx);
        assert_eq!(parse_remote_url("  https://GitHub.com/citizenfx/cfx-server-data.git\n"), cfx);
        assert_eq!(parse_remote_url("http://github.com/citizenfx/cfx-server-data"), cfx);
        assert_eq!(parse_remote_url("https://user:tok@github.com/citizenfx/cfx-server-data.git"), cfx);
        assert_eq!(parse_remote_url("git@github.com:citizenfx/cfx-server-data.git"), cfx);
        assert_eq!(parse_remote_url("git@github.com:citizenfx/cfx-server-data"), cfx);
        assert_eq!(parse_remote_url("ssh://git@github.com/citizenfx/cfx-server-data.git"), cfx);
        assert_eq!(parse_remote_url("ssh://git@github.com:22/citizenfx/cfx-server-data"), cfx);
        assert_eq!(parse_remote_url("git://github.com/citizenfx/cfx-server-data.git"), cfx);
        assert_eq!(
            parse_remote_url("https://git.corp.example.com/team/redm-scripts.git"),
            parts("git.corp.example.com", "team", "redm-scripts")
        );
        assert_eq!(
            parse_remote_url("git@ghe.corp.example.com:team/redm-scripts"),
            parts("ghe.corp.example.com", "team", "redm-scripts")
        );
        assert_eq!(
            parse_remote_url("https://gitlab.com/group/sub/repo.git"),
            parts("gitlab.com", "group/sub", "repo")
        );
        // Address with no owner/repo (the real FreshServer case): host only, so not usable.
        assert_eq!(parse_remote_url("https://github.com/"), parts("github.com", "", ""));
        assert_eq!(parse_remote_url("https://github.com/citizenfx"), parts("github.com", "", ""));
        // Local paths are not hosted repositories.
        assert_eq!(parse_remote_url(r"C:\repos\server.git"), None);
        assert_eq!(parse_remote_url("C:/repos/server.git"), None);
        assert_eq!(parse_remote_url("/srv/git/server.git"), None);
        assert_eq!(parse_remote_url("file:///C:/repos/server.git"), None);
        assert_eq!(parse_remote_url(""), None);

        assert!(is_known_upstream_owner("citizenfx"));
        assert!(is_known_upstream_owner("VORPCORE"));
        assert!(is_known_upstream_owner("FeatherFramework"));
        assert!(!is_known_upstream_owner("BryceCanyonCounty"));
        assert!(!is_known_upstream_owner("someone"));
    }

    fn git_ok(dir: &Path, args: &[&str]) -> String {
        let (ok, out, err) = run_git(dir, args).unwrap();
        assert!(ok, "git {:?} failed: {}", args, err);
        out
    }

    fn new_repo(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        git_ok(dir, &["init", "-q"]);
        git_ok(dir, &["config", "user.name", "Me"]);
        git_ok(dir, &["config", "user.email", "me@example.com"]);
        git_ok(dir, &["config", "commit.gpgsign", "false"]);
    }

    fn commit_as(dir: &Path, email: &str, file: &str) {
        write(dir, file, email);
        git_ok(dir, &["add", "--", file]);
        let author = format!("Someone <{}>", email);
        git_ok(dir, &["commit", "-q", "-m", file, "--author", &author]);
    }

    #[test]
    fn foreign_remote_detected_by_commits_and_by_owner() {
        let tmp = TempDir::new("foreign");
        let repo = tmp.0.join("server-data");
        new_repo(&repo);

        // No commits and no remote: nothing to judge.
        let info = git_setup_info(&repo).unwrap();
        assert!(info.is_git_repo && info.workspace_is_repo_root && !info.has_commits);
        assert!(!info.remote_looks_foreign && !info.remote_usable);

        git_ok(&repo, &["remote", "add", "origin", "https://github.com/someone/thing.git"]);
        commit_as(&repo, "radon@cfx.re", "a.txt");
        let info = git_setup_info(&repo).unwrap();
        assert_eq!(info.remote_owner, "someone");
        assert_eq!(info.remote_repo, "thing");
        assert!(info.remote_usable);
        assert_eq!(info.own_commit_count, 0);
        assert!(info.remote_looks_foreign, "none of the commits are mine");

        commit_as(&repo, "ME@example.com", "b.txt");
        let info = git_setup_info(&repo).unwrap();
        assert_eq!(info.own_commit_count, 1);
        assert!(!info.remote_looks_foreign, "one commit is mine");

        git_ok(&repo, &["remote", "set-url", "origin", "git@github.com:citizenfx/cfx-server-data.git"]);
        let info = git_setup_info(&repo).unwrap();
        assert!(info.remote_looks_foreign, "known upstream owner");

        // An address with no owner/repo is not usable, but a copy is still a copy.
        git_ok(&repo, &["remote", "set-url", "origin", "https://github.com/"]);
        let info = git_setup_info(&repo).unwrap();
        assert!(!info.remote_usable);
        assert!(!info.remote_looks_foreign, "my commits are here and the owner is unknown");

        // Made their own: the copy is kept as upstream and origin is the user's repository, even
        // before the user's first commit.
        let mine2 = tmp.0.join("fresh-copy");
        new_repo(&mine2);
        commit_as(&mine2, "radon@cfx.re", "a.txt");
        git_ok(&mine2, &["remote", "add", "origin", "https://github.com/citizenfx/cfx-server-data.git"]);
        git_make_own(&mine2).unwrap();
        git_ok(&mine2, &["remote", "add", "origin", "https://github.com/me/my-server.git"]);
        let info = git_setup_info(&mine2).unwrap();
        assert_eq!(info.own_commit_count, 0);
        assert!(!info.remote_looks_foreign, "origin is the user's own repository now");

        // Detached HEAD still counts the commits.
        git_ok(&repo, &["checkout", "-q", "--detach", "HEAD"]);
        let info = git_setup_info(&repo).unwrap();
        assert!(info.branch.is_empty());
        assert_eq!(info.own_commit_count, 1);
    }

    #[test]
    fn make_it_your_own_renames_origin_and_keeps_existing_upstream() {
        let tmp = TempDir::new("makeown");
        let repo = tmp.0.join("server-data");
        new_repo(&repo);
        commit_as(&repo, "radon@cfx.re", "a.txt");

        assert!(git_make_own(&repo).is_err(), "no origin yet");

        git_ok(&repo, &["remote", "add", "origin", "https://github.com/citizenfx/cfx-server-data.git"]);
        assert_eq!(git_make_own(&repo).unwrap(), "upstream");
        let remotes = git_ok(&repo, &["remote"]);
        assert_eq!(remotes.lines().collect::<Vec<_>>(), vec!["upstream"]);
        let info = git_setup_info(&repo).unwrap();
        assert!(info.remote_url.is_empty() && !info.remote_looks_foreign);
        assert_eq!(info.kept_upstream, "citizenfx/cfx-server-data");
        assert!(git_make_own(&repo).is_err(), "nothing left to set aside");

        // `upstream` already taken: the old origin gets the next free name, nothing is overwritten.
        git_ok(&repo, &["remote", "add", "origin", "https://github.com/VORPCORE/vorp_core-lua.git"]);
        assert_eq!(git_make_own(&repo).unwrap(), "upstream-2");
        assert_eq!(
            git_ok(&repo, &["remote", "get-url", "upstream"]).trim(),
            "https://github.com/citizenfx/cfx-server-data.git"
        );
        assert_eq!(
            git_ok(&repo, &["remote", "get-url", "upstream-2"]).trim(),
            "https://github.com/VORPCORE/vorp_core-lua.git"
        );
    }

    #[test]
    fn scripts_are_found_through_nested_category_folders() {
        let tmp = TempDir::new("scripts");
        let root = tmp.0.join("server-data");
        let manifest = "fx_version 'cerulean'\n";
        write(&root, "server.cfg", "");
        write(&root, "resources/[core]/[nested]/alpha/fxmanifest.lua", manifest);
        write(&root, "resources/[core]/[nested]/alpha/sub/inner/fxmanifest.lua", manifest);
        write(&root, "resources/beta/__resource.lua", manifest);
        write(&root, "resources/[cat]/gamma/fxmanifest.lua", manifest);
        write(&root, "resources/[cat]/node_modules/pkg/fxmanifest.lua", manifest);
        write(&root, "resources/[cat]/stream/x/fxmanifest.lua", manifest);
        write(&root, "cache/files/old/fxmanifest.lua", manifest);
        write(&root, ".scout/thing/fxmanifest.lua", manifest);
        write(&root, "a/b/c/d/e/f/g/too_deep/fxmanifest.lua", manifest);

        // The server is a repository, gamma has its own with a remote.
        new_repo(&root);
        let gamma = root.join("resources/[cat]/gamma");
        new_repo(&gamma);
        git_ok(&gamma, &["remote", "add", "origin", "git@github.com:me/gamma.git"]);

        let list = git_list_scripts(&root).unwrap();
        assert!(list.workspace_is_repo);
        let rels: Vec<&str> = list.scripts.iter().map(|s| s.rel_path.as_str()).collect();
        assert_eq!(
            rels,
            vec!["resources/[cat]/gamma", "resources/[core]/[nested]/alpha", "resources/beta"]
        );
        let g = &list.scripts[0];
        assert_eq!(g.name, "gamma");
        assert!(g.has_own_repo && g.parent_tracks);
        assert_eq!((g.remote_owner.as_str(), g.remote_repo.as_str()), ("me", "gamma"));
        assert!(!list.scripts[1].has_own_repo && !list.scripts[1].parent_tracks);

        // The script is opened on its own: Git sees it as its own repository inside the server's.
        let info = git_setup_info(&gamma).unwrap();
        assert!(info.workspace_is_repo_root);
        assert!(!info.enclosing_repo.is_empty() && !info.enclosing_repo_ignores);

        // A folder that is not yet its own repository is part of the server's.
        let alpha = root.join("resources/[core]/[nested]/alpha");
        let info = git_setup_info(&alpha).unwrap();
        assert!(info.is_git_repo && !info.workspace_is_repo_root);

        // Leaving it out: one escaped line, added once, and Git agrees it is ignored.
        let msg = git_ignore_in_parent_repo(&gamma).unwrap();
        assert!(msg.contains("gamma"));
        git_ignore_in_parent_repo(&gamma).unwrap();
        git_ignore_in_parent_repo(&alpha).unwrap();
        let ignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert_eq!(
            ignore.lines().collect::<Vec<_>>(),
            vec![r"/resources/\[cat\]/gamma/", r"/resources/\[core\]/\[nested\]/alpha/"]
        );
        let list = git_list_scripts(&root).unwrap();
        assert!(!list.scripts[0].parent_tracks);
        assert!(git_setup_info(&gamma).unwrap().enclosing_repo_ignores);
        // Unescaped, `[cat]` would match the one-letter folder `c` too. It must stay tracked.
        write(&root, "resources/c/gamma/fxmanifest.lua", manifest);
        assert!(!parent_ignores(&root.join("resources/c"), "gamma"));
        assert!(parent_ignores(&root.join("resources/[cat]"), "gamma"));

        // A folder that is both the server and a script is listed first, as the open folder.
        write(&root, "fxmanifest.lua", manifest);
        let list = git_list_scripts(&root).unwrap();
        assert!(list.scripts[0].is_workspace_root && list.scripts[0].rel_path.is_empty());
        // The open folder, the three scripts, and resources/c/gamma added above.
        assert_eq!(list.scripts.len(), 5);
    }

    #[test]
    fn setup_info_outside_a_repository_and_without_remote() {
        let tmp = TempDir::new("norepo");
        let info = git_setup_info(&tmp.0).unwrap();
        assert!(info.git_installed && !info.is_git_repo);
        assert!(!info.remote_looks_foreign && info.enclosing_repo.is_empty());
    }
}
