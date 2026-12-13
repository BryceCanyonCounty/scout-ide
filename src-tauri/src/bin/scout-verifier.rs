//! Scout-RedM Deterministic RLVR / GRPO Reward Oracle CLI (`scout-verifier`)
//! Reads JSON `{ "code": "...", "file_path": "client/main.lua" }` on stdin
//! and outputs a deterministic reward score in [-1.0, 1.0] using Scout's
//! Lua 5.4 parser, RedLookup native index, linter, and mock VM.
//! REDLOOKUP_DATA seeds an empty index. SCOUT_VERIFIER_DB sets its path.

use anyhow::{bail, Context, Result};
use scout_ide_lib::analyzer::{classify_file_context, lint_lua_content};
use scout_ide_lib::hmr::{
    scenario::{Evidence, Scenario, Script},
    simulator::{check_lua_syntax, run_headless_lua, run_scenario},
};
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
    task: Option<Scenario>,
}

#[derive(Debug, Serialize)]
struct VerifyResponse {
    syntax_ok: bool,
    unverified_hashes: usize,
    lint_errors: usize,
    lint_warnings: usize,
    sim_ok: bool,
    grading: &'static str,
    behavior_ok: Option<bool>,
    evidence: Option<Evidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sim_error: Option<String>,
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
    if env::args().nth(1).as_deref() == Some("--prepare-reference") {
        if let Err(error) = scout_ide_lib::redlookup::catalog::prepare_fixture() {
            eprintln!("Could not prepare test reference: {error:#}");
            std::process::exit(1);
        }
        return;
    }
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
    let requested = req
        .task
        .as_ref()
        .is_some_and(|task| !task.actions.is_empty());
    let sim = syntax_ok.then(|| match req.task {
        Some(mut task) => {
            // Instructor-supplied fixtures precede the submission. Never let outputs supply the oracle.
            task.scripts.push(Script {
                path: file_path.clone(),
                code: req.code,
            });
            run_scenario("rlvr_eval", task, Some(&redlookup))
        }
        None => run_headless_lua("rlvr_eval", &file_path, &req.code, Some(&redlookup)),
    });
    let sim_ok = sim.as_ref().is_some_and(|s| s.ok);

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

    let evidence = sim.as_ref().and_then(|s| s.evidence.clone());
    let behavior_ok = requested.then(|| {
        sim_ok
            && evidence
                .as_ref()
                .is_some_and(|e| !e.checks.is_empty() && e.checks.iter().all(|c| c.passed))
    });
    reward = match behavior_ok {
        Some(true) => 0.6 + 0.4 * reward,
        Some(false) => (0.3 * reward - 0.6).min(-0.3),
        None => reward.min(0.4),
    };
    if !sim_ok || !syntax_ok || unverified_hashes > 0 || lint_errors > 0 {
        reward = reward.min(0.0);
    }
    let resp = VerifyResponse {
        grading: if requested { "behavior" } else { "structure" },
        behavior_ok,
        evidence,
        syntax_ok,
        unverified_hashes,
        lint_errors,
        lint_warnings,
        sim_ok,
        sim_error: sim.and_then(|s| s.error),
        reward: reward.clamp(-1.0, 1.0),
    };
    println!("{}", serde_json::to_string(&resp).unwrap());
}
