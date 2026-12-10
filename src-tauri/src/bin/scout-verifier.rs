//! Scout-RedM Deterministic RLVR / GRPO Reward Oracle CLI (`scout-verifier`)
//! Reads JSON `{ "code": "...", "file_path": "client/main.lua" }` on stdin
//! and outputs a deterministic reward score in [-1.0, 1.0] using Scout's
//! Lua 5.4 parser, RedLookup native index, linter, and mock VM.
//! REDLOOKUP_DATA seeds an empty index. SCOUT_VERIFIER_DB sets its path.

use anyhow::{bail, Context, Result};
use scout_ide_lib::analyzer::{classify_file_context, lint_lua_content};
use scout_ide_lib::hmr::simulator::{check_lua_syntax, run_headless_lua};
use scout_ide_lib::redlookup::RedLookupEngine;
use serde::{Deserialize, Serialize};
use std::env;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Deserialize)]
struct VerifyRequest {
    code: String,
    file_path: Option<String>,
}

#[derive(Debug, Serialize)]
struct VerifyResponse {
    syntax_ok: bool,
    unverified_hashes: usize,
    lint_errors: usize,
    lint_warnings: usize,
    sim_ok: bool,
    reward: f64,
}

fn open_redlookup() -> Result<Arc<RedLookupEngine>> {
    let db_path = env::var_os("SCOUT_VERIFIER_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("scout-ide")
                .join("redlookup.db")
        });
    let engine = RedLookupEngine::open(db_path)?;
    if engine.stats()?.natives == 0 {
        let data_dir = env::var_os("REDLOOKUP_DATA").map(PathBuf::from).context(
            "RedLookup index is empty. Set REDLOOKUP_DATA to a RedLookup data directory.",
        )?;
        if engine.ingest_from_data_dir(&data_dir)?.natives == 0 {
            bail!("RedLookup dataset at {} has no natives", data_dir.display());
        }
    }
    Ok(Arc::new(engine))
}

fn main() {
    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        eprintln!("Failed reading stdin");
        std::process::exit(1);
    }

    let req: VerifyRequest = match serde_json::from_str(&input) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Invalid JSON input: {}", e);
            std::process::exit(2);
        }
    };

    let file_path = req
        .file_path
        .unwrap_or_else(|| "client/main.lua".to_string());
    let ctx = classify_file_context(&file_path);
    let redlookup = open_redlookup().unwrap_or_else(|err| {
        eprintln!("{err:#}");
        std::process::exit(1);
    });

    // 1. Real Lua 5.4 syntax check
    let syntax_ok = check_lua_syntax(&file_path, &req.code).is_none();

    // 2. Deterministic RedM Linter (hashes, manifest, resmon, security, lifecycle)
    let diags = lint_lua_content(&file_path, &req.code, &ctx, Some(redlookup.as_ref()));
    let unverified_hashes = diags.iter().filter(|d| d.code == "REDM003").count();
    let lint_errors = diags.iter().filter(|d| d.severity == "error").count();
    let lint_warnings = diags.iter().filter(|d| d.severity == "warning").count();

    // 3. Headless Cfx/RedM Lua 5.4 Simulator execution
    let sim_ok = if syntax_ok {
        run_headless_lua("rlvr_eval", &file_path, &req.code, Some(&redlookup)).ok
    } else {
        false
    };

    // Composite RLVR Reward in [-1.0, 1.0]
    let mut reward = 0.0_f64;
    if syntax_ok {
        reward += 0.30;
    } else {
        reward -= 0.50;
    }
    if unverified_hashes == 0 {
        reward += 0.30;
    } else {
        reward -= 0.45 * (unverified_hashes as f64).min(2.0);
    }
    if lint_errors == 0 && lint_warnings == 0 {
        reward += 0.20;
    } else {
        reward -= 0.10 * (lint_errors as f64) + 0.04 * (lint_warnings as f64);
    }
    if sim_ok {
        reward += 0.20;
    }

    let resp = VerifyResponse {
        syntax_ok,
        unverified_hashes,
        lint_errors,
        lint_warnings,
        sim_ok,
        reward: reward.clamp(-1.0, 1.0),
    };
    println!("{}", serde_json::to_string(&resp).unwrap());
}
