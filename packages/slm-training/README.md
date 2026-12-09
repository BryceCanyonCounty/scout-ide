# Scout-RedM (`Qwen3.5-4B` Primary / `Qwen3.5-2B` Lite) — 2-Stage SFT + RLVR/GRPO Pipeline

Trains Scout IDE's built-in, ultra-fast local RedM (`rdr3`) / Cfx.re Lua 5.4 model using **2026 SOTA `Qwen3.5-4B` (~2.6 GB `Q4_K_M`)** and **`Qwen3.5-2B` (~1.3 GB `Q4_K_M` for RDR2 CPU Guard mode)** — Gated DeltaNet hybrid linear attention, 262K native context, native tool calling, toggleable thinking mode, and native vision.

## Training Stages
1. **Corpus Harvest (`fetch_redm_corpus.mjs`):** Pulls 25+ official & community RedM/Cfx.re repos (`femga/rdr3_discoveries`, `alloc8or/rdr3-nativedb-data`, `citizenfx/natives`, `FeatherFramework/*`, `BryceCanyonCounty/*`, `VORPCORE/*`, `rsg-core`, `redem_roleplay`, `jo_libs`, `kibook/*`, `oxmysql`, `ox_lib`).
2. **Multi-Task Dataset Builder (`build_dataset.mjs`):** Combines all **29,967 RedLookup entries**, harvested repos + discoveries, local RedM servers, **Next-Edit Prediction (NES)** `<original>`/`<updated>` pairs, Lua 5.4 FIM slices, tool-calling + abstention examples, and an RLVR prompt bank.
3. **Stage 1 SFT + Stage 2 RLVR/GRPO (`train_scout_qwen35.py`):**
   - Stage 1: Unsloth QLoRA SFT on `Qwen/Qwen3.5-4B` (or `Qwen/Qwen3.5-2B`).
   - Stage 2: GRPO/RLVR scored deterministically in `<15ms` by Scout's own Rust oracle (`src-tauri/target/debug/scout-verifier.exe` — `mlua` Lua 5.4 syntax check + 29,967-entry RedLookup hash check + RedM linter + headless Cfx simulator) to crush native-hash hallucinations and syntax errors!
   - Exports `scout-redm-4b-q4_k_m.gguf` / `scout-redm-2b-q4_k_m.gguf` straight into `%LOCALAPPDATA%\scout-ide\models\` and `src-tauri/binaries/`.

## Run Commands
```powershell
# 1. Harvest 25+ RedM repos & rdr3_discoveries
node packages/slm-training/fetch_redm_corpus.mjs

# 2. Build deduplicated 95/5 train/eval JSONL + RLVR prompt bank
node packages/slm-training/build_dataset.mjs

# 3. Train Qwen3.5-4B (or --size 2b) with SFT + RLVR/GRPO & export Q4_K_M GGUF
python packages/slm-training/train_scout_qwen35.py --size 4b --rlvr
```
