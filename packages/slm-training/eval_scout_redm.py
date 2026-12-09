"""
Scout-RedM Deterministic Evaluation Benchmark (`eval_scout_redm.py`)
Measures Base Qwen3.5-4B vs Trained Scout-RedM-4B across 16 RedM engineering challenges
scored deterministically by Rust `scout-verifier.exe` (Lua 5.4 syntax, 29,967-entry RedLookup
hash verification, RedM security/resmon/lifecycle linter, and headless Cfx Lua 5.4 VM).

Usage:
  .venv\\Scripts\\python.exe eval_scout_redm.py --endpoint http://127.0.0.1:47322/v1 --model scout-redm-4b
"""
import argparse
import json
import re
import subprocess
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent
_REL_VERIFIER = ROOT.parent.parent / "src-tauri" / "target" / "release" / "scout-verifier.exe"
_DBG_VERIFIER = ROOT.parent.parent / "src-tauri" / "target" / "debug" / "scout-verifier.exe"
VERIFIER_BIN = _REL_VERIFIER if _REL_VERIFIER.is_file() else _DBG_VERIFIER

BENCHMARK = [
    ("invisible_ped_fix", "client/peds.lua", "Write RedM Lua 5.4 code to spawn ped `a_m_m_valtownfolk_01` at coords vector3(-365.4, 791.2, 116.1) so it is visible (not invisible) and delete it on onResourceStop.", ["0x283978A15512B2FE", "onResourceStop"]),
    ("adaptive_resmon_loop", "client/loop.lua", "Write a 0.00ms idle resmon proximity loop checking distance to vector3(-310.0, 806.0, 118.9) and showing a prompt only within 3.0 meters.", ["Wait(sleep)", "1000"]),
    ("vorp_modern_server_shop", "server/shop.lua", "Write a server-authoritative VORP Core purchase handler using modern exports.vorp_core:GetCore() and parameterized MySQL.prepare.await.", ["exports.vorp_core:GetCore", "MySQL.prepare"]),
    ("feather_menu_page", "client/menu.lua", "Write a Feather Menu registration with a header and button that triggers a server event and closes cleanly on onResourceStop.", ["feather-menu", "onResourceStop"]),
    ("bcc_hold_prompt", "client/prompt.lua", "Write a bcc-utils hold prompt using control hash 0x760A9C6F (G key) with clean onResourceStop teardown.", ["bcc-utils", "0x760A9C6F", "onResourceStop"]),
    ("rdr3_fxmanifest", "fxmanifest.lua", "Write a valid RedM Lua 5.4 fxmanifest.lua with rdr3_warning, oxmysql, client/main.lua, server/main.lua, and ui_page.", ["rdr3_warning", "lua54", "rdr3"]),
    ("dataview_struct", "client/dataview.lua", "Write RedM Lua 5.4 code using DataView.ArrayBuffer with 8-byte stride to pack an int32 at offset 0 and float32 at offset 8.", ["DataView.ArrayBuffer", "8"]),
    ("nui_callback_safety", "client/nui.lua", "Write a RedM NUI client script with RegisterNUICallback('close') that invokes cb({ ok = true }) and clears SetNuiFocus(false, false) on onResourceStop.", ["RegisterNUICallback", "SetNuiFocus(false, false)", "onResourceStop"]),
    ("rsg_core_server", "server/rsg.lua", "Write an RSG-Core server event using exports['rsg-core']:GetCoreObject() that validates quantity server-side before giving an item.", ["rsg-core", "RegisterNetEvent"]),
    ("compile_time_joaat", "client/horse.lua", "Spawn an `a_c_horse_arabian_white` horse using Lua 5.4 compile-time backtick hashing (not GetHashKey) and clean it up on onResourceStop.", ["`a_c_horse_arabian_white`", "onResourceStop"]),
    ("blip_saloon_cleanup", "client/blip.lua", "Create a `blip_saloon` map blip at Valentine (-310.0, 806.0, 118.9) and remove it in onResourceStop.", ["blip_saloon", "RemoveBlip", "onResourceStop"]),
    ("jo_libs_bridge", "server/bridge.lua", "Write a jo_libs cross-framework RedM server event using jo.framework:getUser(src).", ["jo.framework", "RegisterNetEvent"]),
]


def extract_lua(text: str) -> str:
    m = re.search(r"```(?:lua)?\s*\n([\s\S]*?)```", text)
    return m.group(1).strip() if m else text.strip()


def call_model(endpoint: str, model: str, prompt: str) -> str:
    url = endpoint.rstrip("/") + "/chat/completions"
    body = json.dumps({
        "model": model,
        "temperature": 0.1,
        "max_tokens": 768,
        "chat_template_kwargs": {"enable_thinking": False},
        "messages": [
            {"role": "system", "content": "You are Scout-RedM, a RedM (RDR3) Lua 5.4 expert. Output clean, complete Lua code in a ```lua``` block."},
            {"role": "user", "content": prompt},
        ],
    }).encode("utf-8")
    req = urllib.request.Request(url, data=body, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=45) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    return data["choices"][0]["message"]["content"]


def verify_lua(file_path: str, code: str) -> dict:
    proc = subprocess.run(
        [str(VERIFIER_BIN)],
        input=json.dumps({"code": code, "file_path": file_path}),
        text=True,
        capture_output=True,
        timeout=5,
    )
    return json.loads(proc.stdout.strip())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--endpoint", default="http://127.0.0.1:47322/v1")
    parser.add_argument("--model", default="scout-redm-4b")
    args = parser.parse_args()

    results = []
    for name, fpath, prompt, must_contain in BENCHMARK:
        reply = call_model(args.endpoint, args.model, prompt)
        code = extract_lua(reply)
        ver = verify_lua(fpath, code)
        kw_hits = sum(1 for kw in must_contain if kw.lower() in code.lower())
        kw_score = kw_hits / max(1, len(must_contain))
        passed = ver["syntax_ok"] and ver["unverified_hashes"] == 0 and ver["lint_errors"] == 0 and kw_score >= 0.8
        results.append({"task": name, "passed": passed, "kw_score": kw_score, **ver})
        mark = "PASS" if passed else "FAIL"
        print(f"[{mark}] {name:<24} reward={ver['reward']:+.2f} syntax={ver['syntax_ok']} bad_hash={ver['unverified_hashes']} kw={kw_hits}/{len(must_contain)}")

    pass_rate = sum(1 for r in results if r["passed"]) / len(results) * 100.0
    avg_reward = sum(r["reward"] for r in results) / len(results)
    hallucinations = sum(r["unverified_hashes"] for r in results)
    print(f"\n=== Scout-RedM Benchmark Summary ({args.model}) ===")
    print(f"Pass@1: {pass_rate:.1f}% ({sum(1 for r in results if r['passed'])}/{len(results)}) | Avg RLVR Reward: {avg_reward:+.3f} | Hallucinated Hashes: {hallucinations}")


if __name__ == "__main__":
    main()
