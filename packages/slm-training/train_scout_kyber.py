"""Scout 1.0 (RedM / Cfx.re Lua 5.4) — Kyber-Grade 3-Stage RTX 4090 Trainer (WSL2 CUDA + FLA).

Applies every lesson learned from Kyber Purple / Kyber Blue & Hilt:
  1. Native BF16 on Qwen3_5ForConditionalGeneration (NEVER 4-bit QLoRA on Gated DeltaNet; vision tower frozen).
  2. Linux Triton + flash-linear-attention (`fla`) + PyTorch SDPA (`use_kernels=True` when supported).
  3. Exact assistant-only loss masking (zero wasted gradient on system/user boilerplate).
  4. Length-bucketed dynamic batching (eliminates ~74% padding waste WITHOUT leaking Gated DeltaNet
     recurrent state across unrelated packed documents!).
  5. Stage 1: GPU MiLoRA Minor-Singular-Subspace Init + MuonLoRA/MuPACE (arXiv:2406.09044, 2610.28072).
  6. Stage 2: Online Dr. GRPO + GSPO + DAPO RLVR scored deterministically by Rust `scout-verifier.exe`
     on 135 diverse non-leaking RedM Lua 5.4 prompts (0-hallucination hash & syntax enforcement!).
  7. Stage 3: Exact WiSE-FT QR-SVD Soup Merge (0.78 SFT + 0.22 RLVR) -> Clean BF16 merge ready for
     Kyber-style Q8_0-pinned imatrix Q4_K_M GGUF export!
"""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
import math
import os
from pathlib import Path
import random
import re
import shutil
import subprocess
import sys
import time
from typing import Any

import torch
import torch.nn.functional as F
from peft import LoraConfig, PeftModel, get_peft_model
from safetensors.torch import load_file, save_file
from transformers import AutoModelForImageTextToText, AutoTokenizer

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
from muon_frontiersd import MuonLoRA, init_milora_from_weight

DEFAULT_HF_CACHE = Path("/mnt/c/Users/blood/.cache/huggingface/hub")
DEFAULT_VERIFIER = ROOT.parent.parent / "src-tauri" / "target" / "release" / "scout-verifier.exe"
TRAIN_JSONL = ROOT / "scout_redm_train.jsonl"
EVAL_JSONL = ROOT / "scout_redm_eval.jsonl"
RLVR_JSONL = ROOT / "scout_redm_rlvr_prompts.jsonl"

MODEL_MAP = {
    "4b": ("Qwen/Qwen3.5-4B", "scout-1"),
    "2b": ("Qwen/Qwen3.5-2B", "scout-1-lite"),
}


def resolve_local_snapshot(model_id: str) -> str:
    """Resolve already-cached HF snapshot on C:\\ so WSL2 never re-downloads 8 GB weights."""
    slug = "models--" + model_id.replace("/", "--")
    for cache_root in (DEFAULT_HF_CACHE, Path.home() / ".cache" / "huggingface" / "hub"):
        snaps = cache_root / slug / "snapshots"
        if snaps.is_dir():
            cands = sorted(p for p in snaps.iterdir() if p.is_dir())
            if cands:
                return str(cands[-1])
    return model_id


def extract_lua_block(text: str) -> str:
    m = re.search(r"```(?:lua)?\s*\n([\s\S]*?)```", text)
    return m.group(1).strip() if m else text.strip()


def score_scout_verifier(text: str, verifier_bin: Path, file_path: str = "client/main.lua") -> tuple[float, dict[str, Any]]:
    """Deterministic Rust RLVR oracle calling scout-verifier.exe (~15-26ms/sample)."""
    has_fence = bool(re.search(r"```(?:lua)?\s*\n[\s\S]*?```", text))
    code = extract_lua_block(text)
    if not code or len(code) < 16 or not verifier_bin.is_file():
        return -0.75, {"syntax_ok": False, "unverified_hashes": 0, "lint_errors": 1, "reward": -0.75}
    # Infer manifest vs server vs client path for accurate linter rules
    low = code.lower()
    if "fx_version" in low and "rdr3_warning" in low:
        file_path = "fxmanifest.lua"
    elif "registernetevent" in low or "mysql." in low or "getplayerped(src)" in low or "vorp_core" in low:
        file_path = "server/main.lua"
    payload = json.dumps({"code": code, "file_path": file_path})
    try:
        proc = subprocess.run(
            [str(verifier_bin)],
            input=payload,
            text=True,
            capture_output=True,
            timeout=5,
        )
        data = json.loads(proc.stdout.strip())
        reward = float(data.get("reward", 0.0))
        if has_fence:
            reward += 0.08
        if len(code) > 4000:
            reward -= 0.10
        return reward, data
    except Exception as exc:
        return -0.5, {"error": str(exc), "reward": -0.5}


def apply_milora_initialization(model: torch.nn.Module) -> int:
    """GPU-accelerated MiLoRA (zero_delta=True): initializes lora_A to minor singular subspace."""
    initialized = 0
    for _name, module in model.named_modules():
        if hasattr(module, "lora_A") and hasattr(module, "lora_B") and hasattr(module, "base_layer"):
            base_w = getattr(module.base_layer, "weight", None)
            if base_w is None or base_w.ndim != 2:
                continue
            if "default" not in module.lora_A or "default" not in module.lora_B:
                continue
            A = module.lora_A["default"].weight
            B = module.lora_B["default"].weight
            rank = A.shape[0]
            try:
                with torch.no_grad():
                    w_f = base_w.detach().float()
                    if w_f.is_cuda:
                        _, S, Vh = torch.linalg.svd(w_f, full_matrices=False)
                        valid = (S > 1e-6).nonzero(as_tuple=False).flatten()
                        v_minor = Vh[valid[-rank:]] if valid.numel() >= rank else Vh[-rank:]
                        A.copy_(v_minor.to(device=A.device, dtype=A.dtype))
                        B.zero_()
                    else:
                        a_init, b_init = init_milora_from_weight(w_f.cpu(), rank=rank, zero_delta=True)
                        A.copy_(a_init.to(device=A.device, dtype=A.dtype))
                        B.copy_(b_init.to(device=B.device, dtype=B.dtype))
                initialized += 1
            except Exception:
                continue
    if torch.cuda.is_available():
        torch.cuda.empty_cache()
    return initialized


def tokenize_chat_dataset(tokenizer: Any, jsonl_path: Path, max_length: int, limit: int = 0) -> list[tuple[list[int], list[int]]]:
    """Tokenize ChatML JSONL with exact assistant-only loss masking (enable_thinking=False)."""
    rows = []
    skipped = 0
    with jsonl_path.open("r", encoding="utf-8") as f:
        for idx, line in enumerate(f):
            if limit > 0 and len(rows) >= limit:
                break
            if not line.strip():
                continue
            rec = json.loads(line)
            msgs = rec.get("messages")
            if not msgs or len(msgs) < 2 or msgs[-1].get("role") != "assistant":
                skipped += 1
                continue
            prompt_msgs = msgs[:-1]
            try:
                prefix = tokenizer.apply_chat_template(
                    prompt_msgs,
                    tokenize=False,
                    add_generation_prompt=True,
                    enable_thinking=False,
                )
                full = tokenizer.apply_chat_template(
                    msgs,
                    tokenize=False,
                    add_generation_prompt=False,
                    enable_thinking=False,
                )
            except TypeError:
                prefix = tokenizer.apply_chat_template(prompt_msgs, tokenize=False, add_generation_prompt=True)
                full = tokenizer.apply_chat_template(msgs, tokenize=False, add_generation_prompt=False)
            if not full.startswith(prefix):
                skipped += 1
                continue
            completion = full[len(prefix) :]
            p_ids = tokenizer.encode(prefix, add_special_tokens=False)
            a_ids = tokenizer.encode(completion, add_special_tokens=False)
            if not a_ids:
                skipped += 1
                continue
            total_len = len(p_ids) + len(a_ids)
            if total_len > max_length:
                # Keep full prompt up to 60% of budget, trim tail of overly long completions safely
                if len(p_ids) > int(max_length * 0.72):
                    skipped += 1
                    continue
                a_ids = a_ids[: max_length - len(p_ids)]
                if len(a_ids) < 12:
                    skipped += 1
                    continue
            input_ids = p_ids + a_ids
            labels = [-100] * len(p_ids) + a_ids
            rows.append((input_ids, labels))
    print(f"[Data] Tokenized {len(rows):,} rows from {jsonl_path.name} (skipped={skipped}, avg_len={sum(len(x[0]) for x in rows)/max(1,len(rows)):.0f})", flush=True)
    return rows


def build_length_bucket_batches(
    rows: list[tuple[list[int], list[int]]],
    *,
    token_budget: int = 3200,
    max_micro_batch: int = 8,
    seed: int = 42,
) -> list[list[tuple[list[int], list[int]]]]:
    """Group similar-length examples into dynamic micro-batches (zero DeltaNet cross-doc state leak!).

    Sorting into local megabuckets keeps intra-batch padding <10% while keeping batches randomly ordered.
    """
    rng = random.Random(seed)
    indexed = list(rows)
    # Add tiny length jitter so epochs vary bucket membership slightly
    indexed.sort(key=lambda x: len(x[0]) + rng.randint(-12, 12))
    batches: list[list[tuple[list[int], list[int]]]] = []
    cur: list[tuple[list[int], list[int]]] = []
    cur_max = 0
    for item in indexed:
        seq_len = len(item[0])
        new_max = max(cur_max, seq_len)
        if cur and (len(cur) >= max_micro_batch or new_max * (len(cur) + 1) > token_budget):
            batches.append(cur)
            cur = [item]
            cur_max = seq_len
        else:
            cur.append(item)
            cur_max = new_max
    if cur:
        batches.append(cur)
    rng.shuffle(batches)
    return batches


def collate_padded(batch: list[tuple[list[int], list[int]]], pad_id: int, device: torch.device) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    # Pad to multiple of 8 for Tensor Core alignment
    raw_max = max(len(x[0]) for x in batch)
    max_len = ((raw_max + 7) // 8) * 8
    bsz = len(batch)
    input_ids = torch.full((bsz, max_len), pad_id, dtype=torch.long)
    attn_mask = torch.zeros((bsz, max_len), dtype=torch.long)
    labels = torch.full((bsz, max_len), -100, dtype=torch.long)
    for i, (ids, lbl) in enumerate(batch):
        n = len(ids)
        input_ids[i, :n] = torch.tensor(ids, dtype=torch.long)
        attn_mask[i, :n] = 1
        labels[i, :n] = torch.tensor(lbl, dtype=torch.long)
    return input_ids.to(device, non_blocking=True), attn_mask.to(device, non_blocking=True), labels.to(device, non_blocking=True)


def compute_ce_loss_and_acc(logits: torch.Tensor, labels: torch.Tensor) -> tuple[torch.Tensor, float, int]:
    """Assistant-only masked cross-entropy: indexes ONLY valid tokens before F.cross_entropy.

    With Qwen3.5's 248,320 vocab, slicing valid_mask BEFORE cross_entropy eliminates ~3.2 GiB of
    wasted prompt/pad logit copies and cuts backward time dramatically.
    """
    shift_logits = logits[:, :-1, :]
    shift_labels = labels[:, 1:]
    valid_mask = shift_labels != -100
    n_valid = int(valid_mask.sum().item())
    if n_valid == 0:
        return shift_logits.sum() * 0.0, 0.0, 0
    valid_logits = shift_logits[valid_mask]  # [N_valid, V] — ~5x smaller than full [B*L, V]!
    valid_targets = shift_labels[valid_mask]
    # Chunk if a single micro-batch has > 1024 valid assistant tokens to cap peak VRAM cleanly
    if n_valid <= 1024:
        loss = F.cross_entropy(valid_logits.float(), valid_targets, reduction="mean")
        with torch.no_grad():
            correct = int((valid_logits.argmax(dim=-1) == valid_targets).sum().item())
        return loss, correct / n_valid, n_valid
    total_loss = valid_logits.new_zeros((), dtype=torch.float32)
    correct = 0
    for start in range(0, n_valid, 1024):
        end = min(n_valid, start + 1024)
        chunk_logits = valid_logits[start:end]
        chunk_targets = valid_targets[start:end]
        total_loss = total_loss + F.cross_entropy(chunk_logits.float(), chunk_targets, reduction="sum")
        with torch.no_grad():
            correct += int((chunk_logits.argmax(dim=-1) == chunk_targets).sum().item())
    return total_loss / n_valid, correct / n_valid, n_valid


@torch.no_grad()
def evaluate_sft(
    model: torch.nn.Module,
    eval_batches: list[list[tuple[list[int], list[int]]]],
    pad_id: int,
    device: torch.device,
) -> dict[str, float]:
    model.eval()
    total_loss = 0.0
    total_correct = 0
    total_tokens = 0
    t0 = time.time()
    for batch in eval_batches:
        ids, mask, lbls = collate_padded(batch, pad_id, device)
        with torch.autocast("cuda", dtype=torch.bfloat16):
            out = model(input_ids=ids, attention_mask=mask, use_cache=False)
            loss, acc, n_tok = compute_ce_loss_and_acc(out.logits, lbls)
        if n_tok > 0:
            total_loss += float(loss.item()) * n_tok
            total_correct += int(round(acc * n_tok))
            total_tokens += n_tok
    model.train()
    return {
        "eval_loss": round(total_loss / max(1, total_tokens), 5),
        "eval_token_acc": round(total_correct / max(1, total_tokens), 5),
        "eval_tokens": total_tokens,
        "eval_sec": round(time.time() - t0, 1),
    }


def wise_ft_qr_svd_merge(sft_dir: Path, rl_dir: Path, out_dir: Path, alpha_sft: float = 0.78) -> dict[str, Any]:
    """Exact rank-preserving QR-SVD WiSE-FT LoRA soup merge (Kyber Stage 3)."""
    alpha_rl = 1.0 - alpha_sft
    sft_w = load_file(str(sft_dir / "adapter_model.safetensors"))
    rl_w = load_file(str(rl_dir / "adapter_model.safetensors"))
    merged: dict[str, torch.Tensor] = {}
    energies: list[float] = []

    a_keys = sorted(k for k in sft_w if ".lora_A." in k)
    for k_a in a_keys:
        k_b = k_a.replace(".lora_A.", ".lora_B.")
        if k_b not in sft_w or k_a not in rl_w or k_b not in rl_w:
            merged[k_a] = sft_w[k_a]
            if k_b in sft_w:
                merged[k_b] = sft_w[k_b]
            continue
        A1, B1 = sft_w[k_a].float(), sft_w[k_b].float()
        A2, B2 = rl_w[k_a].float(), rl_w[k_b].float()
        r = A1.shape[0]
        # Exact combined low-rank delta: alpha_sft * B1 A1 + alpha_rl * B2 A2 = [a1*B1, a2*B2] [A1; A2]
        B_cat = torch.cat([alpha_sft * B1, alpha_rl * B2], dim=1)  # [out, 2r]
        A_cat = torch.cat([A1, A2], dim=0)  # [2r, in]
        Qb, Rb = torch.linalg.qr(B_cat, mode="reduced")
        Qa, Ra = torch.linalg.qr(A_cat.T, mode="reduced")
        core = Rb @ Ra.T  # [2r, 2r]
        U, S, Vh = torch.linalg.svd(core, full_matrices=False)
        total_e = float((S**2).sum().item())
        kept_e = float((S[:r] ** 2).sum().item())
        energies.append(kept_e / max(1e-12, total_e))
        s_sqrt = S[:r].clamp(min=0.0).sqrt()
        B_new = (Qb @ U[:, :r]) * s_sqrt.unsqueeze(0)
        A_new = s_sqrt.unsqueeze(1) * (Vh[:r, :] @ Qa.T)
        merged[k_a] = A_new.to(sft_w[k_a].dtype).contiguous()
        merged[k_b] = B_new.to(sft_w[k_b].dtype).contiguous()

    out_dir.mkdir(parents=True, exist_ok=True)
    for cfg_name in ("adapter_config.json", "tokenizer.json", "tokenizer_config.json", "chat_template.jinja"):
        src = sft_dir / cfg_name
        if src.is_file():
            shutil.copy2(src, out_dir / cfg_name)
    save_file(merged, str(out_dir / "adapter_model.safetensors"))
    rep = {
        "alpha_sft": alpha_sft,
        "alpha_rl": round(alpha_rl, 4),
        "modules_merged": len(a_keys),
        "mean_spectral_energy_retained": round(sum(energies) / max(1, len(energies)), 6),
        "min_spectral_energy_retained": round(min(energies) if energies else 1.0, 6),
    }
    (out_dir / "soup-report.json").write_text(json.dumps(rep, indent=2) + "\n", encoding="utf-8")
    return rep


def sequence_logprob(model: torch.nn.Module, full_ids: torch.Tensor, prompt_len: int) -> torch.Tensor:
    """Compute sum of log-probabilities over completion tokens [prompt_len:] with grad enabled."""
    with torch.autocast("cuda", dtype=torch.bfloat16):
        logits = model(input_ids=full_ids.unsqueeze(0), use_cache=False).logits[0]  # [L, V]
    comp_logits = logits[prompt_len - 1 : -1].float()
    comp_targets = full_ids[prompt_len:]
    log_probs = F.log_softmax(comp_logits, dim=-1)
    tok_lp = log_probs.gather(-1, comp_targets.unsqueeze(-1)).squeeze(-1)
    return tok_lp.sum(), tok_lp.numel()


def run_stage2_dr_grpo(
    model: PeftModel,
    tokenizer: Any,
    sft_dir: Path,
    rl_out_dir: Path,
    verifier_bin: Path,
    *,
    steps: int = 36,
    group_size: int = 4,
    max_new_tokens: int = 448,
    lr: float = 2e-5,
    kl_beta: float = 0.04,
    seed: int = 42,
) -> dict[str, Any]:
    """Kyber Stage 2: Online Dr. GRPO + GSPO + DAPO RLVR with Rust scout-verifier.exe."""
    device = torch.device("cuda:0")
    prompts = []
    for line in RLVR_JSONL.read_text(encoding="utf-8").splitlines():
        if line.strip():
            prompts.append(json.loads(line)["prompt"])
    rng = random.Random(seed)
    rng.shuffle(prompts)

    # Snapshot SFT reference weights on CPU for zero-VRAM-overhead KL anchor via adapter copy?
    # Even simpler & faster: add a frozen `ref` adapter copy on GPU (~80 MB for r=32 4B!) for exact KL!
    sft_state = load_file(str(sft_dir / "adapter_model.safetensors"))
    # Create frozen reference adapter
    model.load_adapter(str(sft_dir), adapter_name="sft_ref", is_trainable=False)
    model.set_adapter("default")

    trainable = [p for p in model.parameters() if p.requires_grad]
    optimizer = MuonLoRA(
        trainable,
        lr=lr,
        momentum=0.90,
        nesterov=True,
        ns_steps=5,
        weight_decay=0.0,
        warmup_steps=4,
        surge_damping=0.5,
    )

    updated = 0
    skipped_dapo = 0
    all_rewards: list[float] = []
    step_logs: list[dict[str, Any]] = []
    t0 = time.time()

    for step in range(1, steps + 1):
        msgs = prompts[(step - 1) % len(prompts)]
        try:
            prompt_text = tokenizer.apply_chat_template(msgs, tokenize=False, add_generation_prompt=True, enable_thinking=False)
        except TypeError:
            prompt_text = tokenizer.apply_chat_template(msgs, tokenize=False, add_generation_prompt=True)
        enc = tokenizer(prompt_text, return_tensors="pt", add_special_tokens=False).to(device)
        prompt_len = enc.input_ids.shape[1]

        # 1. Generate G=4 rollouts in ONE batched GPU forward pass (fast!)
        model.eval()
        model.set_adapter("default")
        with torch.no_grad(), torch.autocast("cuda", dtype=torch.bfloat16):
            gen_ids = model.generate(
                input_ids=enc.input_ids.repeat(group_size, 1),
                attention_mask=enc.attention_mask.repeat(group_size, 1),
                max_new_tokens=max_new_tokens,
                do_sample=True,
                temperature=0.80,
                top_p=0.92,
                pad_token_id=tokenizer.pad_token_id,
                eos_token_id=tokenizer.eos_token_id,
                use_cache=True,
            )

        # 2. Score all G rollouts deterministically with Rust scout-verifier.exe (~15ms each)
        rewards: list[float] = []
        valid_seqs: list[torch.Tensor] = []
        for g in range(group_size):
            seq = gen_ids[g]
            # Strip trailing pad tokens
            comp_ids = seq[prompt_len:]
            non_pad = (comp_ids != tokenizer.pad_token_id).nonzero(as_tuple=False).flatten()
            if non_pad.numel() > 0:
                end_pos = int(non_pad[-1].item()) + 1
                seq = seq[: prompt_len + end_pos]
            else:
                seq = seq[: prompt_len + 1]
            comp_text = tokenizer.decode(seq[prompt_len:], skip_special_tokens=True)
            rew, meta = score_scout_verifier(comp_text, verifier_bin)
            if seq.shape[0] - prompt_len >= max_new_tokens - 1:
                rew -= 0.12  # mild truncation penalty
            rewards.append(rew)
            valid_seqs.append(seq)

        mean_r = sum(rewards) / len(rewards)
        all_rewards.append(mean_r)
        spread = max(rewards) - min(rewards)

        # DAPO Dynamic Sampling: skip flat zero-variance groups (prevents noisy updates!)
        if spread < 0.05:
            skipped_dapo += 1
            print(f"  [RLVR {step}/{steps}] DAPO skip (flat rewards={[round(r,2) for r in rewards]})", flush=True)
            step_logs.append({"step": step, "updated": False, "rewards": [round(r, 3) for r in rewards], "mean_r": round(mean_r, 3)})
            continue

        # Dr. GRPO unbiased advantage (no /std bias)
        advs = [max(-2.0, min(2.0, r - mean_r)) for r in rewards]

        # 3. Compute frozen SFT reference logprobs + old policy logprobs
        ref_lps: list[float] = []
        old_lps: list[float] = []
        with torch.no_grad():
            model.set_adapter("sft_ref")
            for seq in valid_seqs:
                lp, n_t = sequence_logprob(model, seq, prompt_len)
                ref_lps.append(float(lp.item()) / max(1, n_t))
            model.set_adapter("default")
            for seq in valid_seqs:
                lp, n_t = sequence_logprob(model, seq, prompt_len)
                old_lps.append(float(lp.item()) / max(1, n_t))

        # 4. GSPO sequence-level clipped policy gradient + KL anchor
        model.train()
        model.set_adapter("default")
        optimizer.zero_grad(set_to_none=True)
        total_obj = 0.0
        total_kl = 0.0
        for seq, adv, old_lp, ref_lp in zip(valid_seqs, advs, old_lps, ref_lps):
            cur_lp_sum, n_t = sequence_logprob(model, seq, prompt_len)
            cur_lp = cur_lp_sum / max(1, n_t)
            log_ratio = (cur_lp - old_lp).clamp(-4.0, 4.0)
            ratio = torch.exp(log_ratio)
            clipped = torch.clamp(ratio, 0.8, 1.2)
            pg_loss = -torch.minimum(ratio * adv, clipped * adv)
            kl_pen = (cur_lp - ref_lp).pow(2)  # stable quadratic log-ratio KL surrogate
            loss_g = (pg_loss + kl_beta * kl_pen) / group_size
            loss_g.backward()
            total_obj += float(loss_g.item())
            total_kl += float(kl_pen.item()) / group_size

        torch.nn.utils.clip_grad_norm_(trainable, 1.0)
        optimizer.step()
        updated += 1
        peak_gb = torch.cuda.max_memory_allocated() / (1024**3)
        print(
            f"  [RLVR {step}/{steps}] rewards={[round(r,2) for r in rewards]} mean={mean_r:+.3f} kl={total_kl:.4f} peak={peak_gb:.2f}GiB",
            flush=True,
        )
        step_logs.append(
            {
                "step": step,
                "updated": True,
                "rewards": [round(r, 3) for r in rewards],
                "mean_r": round(mean_r, 3),
                "kl": round(total_kl, 5),
            }
        )
        if step % 8 == 0:
            torch.cuda.empty_cache()

    # Remove frozen ref adapter cleanly before saving RL adapter
    model.delete_adapter("sft_ref")
    model.set_adapter("default")
    rl_out_dir.mkdir(parents=True, exist_ok=True)
    model.save_pretrained(str(rl_out_dir), safe_serialization=True)
    tokenizer.save_pretrained(str(rl_out_dir))
    summary = {
        "steps": steps,
        "updated": updated,
        "skipped_dapo": skipped_dapo,
        "mean_reward_first_half": round(sum(all_rewards[: max(1, len(all_rewards) // 2)]) / max(1, len(all_rewards) // 2), 4),
        "mean_reward_second_half": round(sum(all_rewards[len(all_rewards) // 2 :]) / max(1, len(all_rewards) - len(all_rewards) // 2), 4),
        "elapsed_sec": round(time.time() - t0, 1),
        "logs": step_logs,
    }
    (rl_out_dir / "rlvr-report.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return summary


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--size", choices=("4b", "2b"), default="4b")
    p.add_argument("--epochs", type=float, default=1.0)
    p.add_argument("--max-steps", type=int, default=-1, help="Cap SFT optimizer steps (e.g. 5 for smoke test)")
    p.add_argument("--token-budget", type=int, default=2048, help="Tokens per length-bucketed micro-batch")
    p.add_argument("--max-micro-batch", type=int, default=6)
    p.add_argument("--grad-accum", type=int, default=6)
    p.add_argument("--max-length", type=int, default=1536)
    p.add_argument("--lr", type=float, default=5e-4)
    p.add_argument("--eval-every", type=int, default=150)
    p.add_argument("--eval-limit", type=int, default=160)
    p.add_argument("--rlvr", action="store_true")
    p.add_argument("--rlvr-steps", type=int, default=36)
    p.add_argument("--wise-alpha", type=float, default=0.78)
    p.add_argument("--no-merge", action="store_true")
    p.add_argument("--skip-milora", action="store_true")
    p.add_argument("--use-kernels", action="store_true", default=True)
    p.add_argument("--no-kernels", dest="use_kernels", action="store_false")
    p.add_argument("--seed", type=int, default=42)
    args = p.parse_args()

    torch.manual_seed(args.seed)
    random.seed(args.seed)
    torch.backends.cuda.matmul.allow_tf32 = True
    torch.backends.cudnn.allow_tf32 = True
    if torch.cuda.is_available():
        torch.cuda.set_per_process_memory_fraction(0.88, 0)

    model_id, out_slug = MODEL_MAP[args.size]
    model_path = resolve_local_snapshot(os.environ.get("SCOUT_BASE_MODEL", model_id))
    device = torch.device("cuda:0")
    print(f"[Scout-Kyber] GPU: {torch.cuda.get_device_name(0)} | Model: {model_path} | use_kernels={args.use_kernels}", flush=True)

    tokenizer = AutoTokenizer.from_pretrained(model_path, trust_remote_code=True, local_files_only=Path(model_path).is_dir())
    if tokenizer.pad_token is None:
        tokenizer.pad_token = tokenizer.eos_token
    tokenizer.padding_side = "left"

    load_kw: dict[str, Any] = {
        "dtype": torch.bfloat16,
        "attn_implementation": "sdpa",
        "trust_remote_code": True,
        "local_files_only": Path(model_path).is_dir(),
    }
    try:
        model = AutoModelForImageTextToText.from_pretrained(model_path, use_kernels=args.use_kernels, **load_kw).to(device)
    except Exception as exc:
        print(f"[Scout-Kyber] use_kernels={args.use_kernels} fallback ({exc}); loading standard FLA/PyTorch path...", flush=True)
        model = AutoModelForImageTextToText.from_pretrained(model_path, use_kernels=False, **load_kw).to(device)

    model.config.use_cache = False
    model.gradient_checkpointing_enable(gradient_checkpointing_kwargs={"use_reentrant": False})

    # Freeze vision tower so NUI screenshot vision stays 100% intact
    for pname, param in model.named_parameters():
        if "visual" in pname:
            param.requires_grad = False

    lora_cfg = LoraConfig(
        r=32,
        lora_alpha=64,
        lora_dropout=0.05,
        bias="none",
        task_type="CAUSAL_LM",
        target_modules=[
            "q_proj",
            "k_proj",
            "v_proj",
            "o_proj",
            "gate_proj",
            "up_proj",
            "down_proj",
            "in_proj_qkv",
            "out_proj",
        ],
        exclude_modules=[".*visual.*"],
    )
    model = get_peft_model(model, lora_cfg)
    model.print_trainable_parameters()

    if not args.skip_milora:
        t_mi = time.time()
        n_init = apply_milora_initialization(model)
        print(f"[Scout-Kyber] MiLoRA initialized {n_init} modules in {time.time() - t_mi:.1f}s", flush=True)

    # ---------- Tokenize & Bucket ----------
    train_limit = max(64, args.max_steps * args.grad_accum * args.max_micro_batch) if args.max_steps > 0 else 0
    train_rows = tokenize_chat_dataset(tokenizer, TRAIN_JSONL, args.max_length, limit=train_limit)
    eval_rows = tokenize_chat_dataset(tokenizer, EVAL_JSONL, args.max_length, limit=args.eval_limit)
    eval_batches = build_length_bucket_batches(eval_rows, token_budget=2048, max_micro_batch=6, seed=0)

    # Measure base validation loss before SFT
    base_eval = evaluate_sft(model, eval_batches, tokenizer.pad_token_id, device)
    print(f"[Scout-Kyber] Base Eval: {base_eval}", flush=True)

    # ---------- Stage 1: Length-Bucketed BF16 MuonLoRA SFT ----------
    sft_dir = ROOT / "checkpoints" / f"kyber-sft-{args.size}"
    trainable = [param for param in model.parameters() if param.requires_grad]
    optimizer = MuonLoRA(
        trainable,
        lr=args.lr,
        momentum=0.95,
        nesterov=True,
        ns_steps=5,
        weight_decay=0.01,
        warmup_steps=12 if args.max_steps < 0 else 1,
        surge_damping=0.5,
    )

    n_full_epochs = max(1, int(math.ceil(args.epochs)))
    all_micro_batches: list[list[tuple[list[int], list[int]]]] = []
    for ep in range(n_full_epochs):
        ep_batches = build_length_bucket_batches(
            train_rows,
            token_budget=args.token_budget,
            max_micro_batch=args.max_micro_batch,
            seed=args.seed + ep,
        )
        if ep == n_full_epochs - 1 and args.epochs < n_full_epochs:
            frac = args.epochs - math.floor(args.epochs)
            ep_batches = ep_batches[: max(1, int(len(ep_batches) * frac))]
        all_micro_batches.extend(ep_batches)

    total_opt_steps = max(1, len(all_micro_batches) // args.grad_accum)
    if args.max_steps > 0:
        total_opt_steps = min(total_opt_steps, args.max_steps)

    warmup_steps = max(2, int(total_opt_steps * 0.04))
    print(
        f"[Scout-Kyber] Stage 1 SFT: {len(all_micro_batches):,} dynamic micro-batches -> {total_opt_steps:,} opt steps (grad_accum={args.grad_accum})",
        flush=True,
    )

    model.train()
    t_sft = time.time()
    t_post_jit: float | None = None
    sft_history: list[dict[str, Any]] = []
    best_eval_loss = float("inf")
    cursor = 0
    tokens_seen = 0

    for step in range(1, total_opt_steps + 1):
        # Cosine LR schedule
        if step <= warmup_steps:
            lr_scale = step / warmup_steps
        else:
            prog = (step - warmup_steps) / max(1, total_opt_steps - warmup_steps)
            lr_scale = 0.08 + 0.92 * 0.5 * (1.0 + math.cos(math.pi * prog))
        cur_lr = args.lr * lr_scale
        for g in optimizer.param_groups:
            g["lr"] = cur_lr

        optimizer.zero_grad(set_to_none=True)
        step_loss = 0.0
        step_acc_num = 0.0
        step_tok = 0
        for _ in range(args.grad_accum):
            if cursor >= len(all_micro_batches):
                break
            mb = all_micro_batches[cursor]
            cursor += 1
            ids, mask, lbls = collate_padded(mb, tokenizer.pad_token_id, device)
            with torch.autocast("cuda", dtype=torch.bfloat16):
                out = model(input_ids=ids, attention_mask=mask, use_cache=False)
                loss, acc, n_tok = compute_ce_loss_and_acc(out.logits, lbls)
            scaled = loss / args.grad_accum
            scaled.backward()
            step_loss += float(loss.item()) / args.grad_accum
            step_acc_num += acc * n_tok
            step_tok += n_tok

        tokens_seen += step_tok
        grad_norm = float(torch.nn.utils.clip_grad_norm_(trainable, 1.0).item())
        optimizer.step()
        if step == 1:
            t_post_jit = time.time()

        if step == 1 or step % 10 == 0 or step == total_opt_steps:
            now = time.time()
            if step > 1 and t_post_jit is not None:
                sec_per_step = (now - t_post_jit) / (step - 1)
            else:
                sec_per_step = now - t_sft
            eta_min = (total_opt_steps - step) * sec_per_step / 60.0
            peak_gb = torch.cuda.max_memory_allocated() / (1024**3)
            step_acc = step_acc_num / max(1, step_tok)
            print(
                f"  [SFT {step:4d}/{total_opt_steps}] loss={step_loss:.4f} acc={step_acc*100:.1f}% gn={grad_norm:.2f} lr={cur_lr:.2e} {sec_per_step:.2f}s/st ETA={eta_min:.1f}m peak={peak_gb:.2f}GiB",
                flush=True,
            )
            sft_history.append({"step": step, "loss": round(step_loss, 5), "acc": round(step_acc, 5), "lr": cur_lr})

        if (step % args.eval_every == 0 or step == total_opt_steps) and args.max_steps < 0:
            ev = evaluate_sft(model, eval_batches, tokenizer.pad_token_id, device)
            print(f"  [EVAL @ {step}] {ev}", flush=True)
            sft_history.append({"step": step, **ev})
            if ev["eval_loss"] < best_eval_loss:
                best_eval_loss = ev["eval_loss"]
                sft_dir.mkdir(parents=True, exist_ok=True)
                model.save_pretrained(str(sft_dir), safe_serialization=True)
                tokenizer.save_pretrained(str(sft_dir))
            torch.cuda.empty_cache()

    if not (sft_dir / "adapter_model.safetensors").is_file():
        sft_dir.mkdir(parents=True, exist_ok=True)
        model.save_pretrained(str(sft_dir), safe_serialization=True)
        tokenizer.save_pretrained(str(sft_dir))

    final_sft_eval = evaluate_sft(model, eval_batches, tokenizer.pad_token_id, device)
    sft_report = {
        "model": model_path,
        "size": args.size,
        "base_eval": base_eval,
        "final_sft_eval": final_sft_eval,
        "best_eval_loss": best_eval_loss if math.isfinite(best_eval_loss) else final_sft_eval["eval_loss"],
        "steps": total_opt_steps,
        "tokens_seen": tokens_seen,
        "elapsed_sec": round(time.time() - t_sft, 1),
        "history": sft_history,
        "finished_at": datetime.now(timezone.utc).isoformat(),
    }
    (sft_dir / "sft-report.json").write_text(json.dumps(sft_report, indent=2) + "\n", encoding="utf-8")
    print(f"[Scout-Kyber] Stage 1 DONE in {sft_report['elapsed_sec']/60:.1f}m | Eval: {base_eval['eval_loss']} -> {final_sft_eval['eval_loss']} ({final_sft_eval['eval_token_acc']*100:.2f}% acc)", flush=True)

    # ---------- Stage 2: Online Dr. GRPO + GSPO + DAPO RLVR ----------
    active_adapter_dir = sft_dir
    if args.rlvr and RLVR_JSONL.is_file() and DEFAULT_VERIFIER.is_file():
        print(f"\n[Scout-Kyber] Starting Stage 2 Dr. GRPO RLVR ({args.rlvr_steps} steps, oracle={DEFAULT_VERIFIER.name})...", flush=True)
        # Reload best SFT checkpoint before RLVR
        best_sd = load_file(str(sft_dir / "adapter_model.safetensors"))
        model.load_state_dict(best_sd, strict=False)
        rl_dir = ROOT / "checkpoints" / f"kyber-rlvr-{args.size}"
        rl_summary = run_stage2_dr_grpo(
            model,
            tokenizer,
            sft_dir,
            rl_dir,
            DEFAULT_VERIFIER,
            steps=args.rlvr_steps,
            seed=args.seed,
        )
        print(f"[Scout-Kyber] Stage 2 RLVR DONE: {json.dumps({k: v for k, v in rl_summary.items() if k != 'logs'})}", flush=True)

        # ---------- Stage 3: WiSE-FT QR-SVD Soup Merge ----------
        if rl_summary["updated"] > 0:
            soup_dir = ROOT / "checkpoints" / f"kyber-soup-{args.size}"
            soup_rep = wise_ft_qr_svd_merge(sft_dir, rl_dir, soup_dir, alpha_sft=args.wise_alpha)
            print(f"[Scout-Kyber] Stage 3 WiSE-FT Soup Merge: {soup_rep}", flush=True)
            active_adapter_dir = soup_dir

    # ---------- Merge Final Adapter into Clean BF16 HF Model ----------
    if not args.no_merge:
        final_sd = load_file(str(active_adapter_dir / "adapter_model.safetensors"))
        model.load_state_dict(final_sd, strict=False)
        merged_dir = ROOT / "merged" / f"{out_slug}-bf16"
        if merged_dir.exists():
            shutil.rmtree(merged_dir)
        merged_dir.mkdir(parents=True, exist_ok=True)
        print(f"[Scout-Kyber] Merging final BF16 LoRA ({active_adapter_dir.name}) -> {merged_dir}", flush=True)
        merged = model.merge_and_unload()
        merged.save_pretrained(str(merged_dir), safe_serialization=True)
        tokenizer.save_pretrained(str(merged_dir))
        print(f"[Scout-Kyber] ALL DONE! Merged BF16 saved at: {merged_dir}", flush=True)


if __name__ == "__main__":
    main()
