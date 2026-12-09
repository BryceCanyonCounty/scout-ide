"""Phase-1 v1.2 RLVR & LoRA training upgrades for Kyber (`MuonLoRA`, `MiLoRA`, `FrontierSD`).

Drop-in, zero-extra-VRAM PyTorch utilities designed for single-GPU (RTX 4090) LoRA SFT & RLVR
(`train_adapter.py` and `train_grpo.py`) and pure-CPU surgical initialization/testing:

1. `MuonLoRA` (`MuPACE`, arXiv:2610.28072):
   - 5-step quintic Newton-Schulz orthogonalization (`zeropower_via_newtonschulz5`) on 2D LoRA
     factors (`lora_A`, `lora_B`), transposing tall matrices so inner Gram products stay `(r, r)`.
   - Momentum + Nesterov lookahead + aspect-ratio RMS scaling (`sqrt(max(1, rows / cols))`) so
     wide `lora_A` (`r x d`) and tall `lora_B` (`d x r`) receive scale-balanced updates.
   - Trajectory-adaptive `MuPACE` step-size pacing (smooth warmup + gradient-surge spike damping)
     with decoupled weight decay and automatic AdamW fallback for 1D/non-matrix parameters.

2. `MiLoRA` Minor-Singular-Subspace Initialization (arXiv:2406.09044 + GGUF Q4_K_M QAT grid):
   - `init_milora_from_weight`: extracts the smallest `r` non-zero singular components on CPU
     (using QR-reduced thin SVD for large rectangular projections) and supports `zero_delta=True`
     default (`A_init = V_minor`, `B_init = 0`) so step-0 forward output matches the frozen
     quantized GGUF base bit-for-bit while constraining `lora_A` to minor directions orthogonal
     to principal pretrained singular vectors, as well as `zero_delta=False` residual subtraction.
   - `dequantize_gguf_q4_k_m_block` / `quantize_gguf_q4_k_m_block` / `init_from_reference_weight`
     for exact `llama.cpp` `block_q4_K` (`QK_K = 256`, 144-byte superblock) grid alignment.

3. `FrontierSD` Error-Frontier Localization & On-Policy Self-Distillation (arXiv:2611.40408, arXiv:2611.35936):
   - `locate_error_frontier`: pinpoints the exact token index separating the low-entropy mastered
     prefix from the first sustained entropy-surge error frontier while ignoring isolated 1-token blips.
   - `build_hindsight_teacher_messages`: constructs a non-mutating privileged hindsight prompt so
     the same 27B model serves as its own `OPSD` teacher without external APIs.
   - `frontiersd_kl_loss`: computes forward/reverse-blended token-level KL supervision localized
     to `[frontier_idx : frontier_idx + scope]` with smooth exponential decay `exp(-(t - f) / tau)`,
     supporting both full/top-k categorical logprobs (`[T, V]`, `[B, T, V]`) and zero-VRAM
     streamed chosen-token logprobs (`[T]`, `[B, T]`).
"""

from __future__ import annotations

import copy
import math
from typing import Iterable

import torch
import torch.nn.functional as F

__all__ = [
    "QK_K",
    "Q4_K_BLOCK_BYTES",
    "zeropower_via_newtonschulz5",
    "MuonLoRA",
    "dequantize_gguf_q4_k_m_block",
    "quantize_gguf_q4_k_m_block",
    "init_milora_from_weight",
    "init_from_reference_weight",
    "locate_error_frontier",
    "build_hindsight_teacher_messages",
    "frontiersd_kl_loss",
]

# llama.cpp Q4_K superblock constants (256 weights packed into 144 bytes)
QK_K = 256
Q4_K_BLOCK_BYTES = 144

# Steep quintic Muon polynomial lifts tiny singular values rapidly into [0.7, 1.15];
# exact quintic polar polynomial (15/8, -10/8, 3/8) then cubically refines singular values -> 1.0.
_MUON_STEEP_QUINTIC = (3.4445, -4.7750, 2.0315)
_POLAR_EXACT_QUINTIC = (1.8750, -1.2500, 0.3750)


def zeropower_via_newtonschulz5(
    G: torch.Tensor,
    steps: int = 5,
    eps: float = 1e-7,
    coeffs: tuple[float, float, float] | None = None,
) -> torch.Tensor:
    """Orthogonalize a 2D matrix `G` (`G -> U @ V.T`) via 5-step quintic Newton-Schulz iteration.

    Transposes tall matrices (`rows > cols`) before iterating so the inner Gram matrix `A = X @ X.T`
    has shape `(min(rows, cols), min(rows, cols))` — `(r, r)` for LoRA factors `lora_A` and `lora_B`!
    By default (`coeffs=None`), runs steep Muon quintic steps `(3.4445, -4.7750, 2.0315)` to lift
    small singular values followed by cubic-convergent quintic polar polish `(1.875, -1.25, 0.375)`
    so `||G_orth @ G_orth.T - I||_F` converges tightly to zero within 5 steps.
    """
    if G.ndim != 2:
        raise ValueError(f"zeropower_via_newtonschulz5 expects a 2D tensor, got shape {tuple(G.shape)}")
    if steps < 1:
        raise ValueError(f"steps must be >= 1, got {steps}")

    X = G.float()
    transposed = X.size(0) > X.size(1)
    if transposed:
        X = X.T

    norm = X.norm()
    if not torch.isfinite(norm) or norm <= eps:
        return torch.zeros_like(G)
    X = X / (norm + eps)

    if coeffs is not None:
        schedule = [coeffs] * steps
    elif steps <= 2:
        schedule = [_POLAR_EXACT_QUINTIC] * steps
    else:
        polish = 2
        schedule = [_MUON_STEEP_QUINTIC] * (steps - polish) + [_POLAR_EXACT_QUINTIC] * polish

    for idx, (a, b, c) in enumerate(schedule):
        A = X @ X.T
        if idx == 0:
            # Tighten Frobenius bound to Schatten-4 spectral upper bound ||X X^T||_F^(1/2) >= ||X||_2
            # at zero extra matmul cost so small singular values converge to 1.0 within 5 steps.
            a_norm = A.norm()
            if torch.isfinite(a_norm) and a_norm > eps:
                s4 = math.sqrt(float(a_norm.item()))
                X = X / s4
                A = A / a_norm
        B = b * A + c * (A @ A)
        X = a * X + B @ X

    if transposed:
        X = X.T
    return X.to(dtype=G.dtype)


class MuonLoRA(torch.optim.Optimizer):
    """Newton-Schulz `Muon` optimizer tailored for LoRA with `MuPACE` trajectory pacing.

    2D parameters (`p.ndim == 2`, e.g. `lora_A` and `lora_B`) are updated with:
      1. EMA momentum + optional Nesterov lookahead,
      2. 5-step quintic Newton-Schulz orthogonalization (`zeropower_via_newtonschulz5`),
      3. Aspect-ratio RMS balance `sqrt(max(1, rows / cols))` so `r x d` and `d x r` LoRA matrices
         induce matched `O(lr)` activation updates,
      4. `MuPACE` trajectory-adaptive step pacing: smooth warmup over `warmup_steps` and automatic
         step damping when `||g|| / ema(||g||)` surges on noisy RLVR rollouts,
      5. Decoupled weight decay.

    Any 1D / non-2D parameters (or groups with `use_muon=False`) automatically fall back to AdamW.
    """

    def __init__(
        self,
        params: Iterable,
        lr: float = 1e-3,
        momentum: float = 0.95,
        nesterov: bool = True,
        ns_steps: int = 5,
        weight_decay: float = 0.01,
        warmup_steps: int = 5,
        surge_damping: float = 0.5,
        min_pace: float = 0.1,
        ema_beta: float = 0.9,
        adamw_lr: float | None = None,
        adamw_betas: tuple[float, float] = (0.9, 0.95),
        eps: float = 1e-8,
    ) -> None:
        if lr < 0.0:
            raise ValueError(f"Invalid learning rate: {lr}")
        if not (0.0 <= momentum < 1.0):
            raise ValueError(f"Invalid momentum: {momentum}")
        if ns_steps < 1:
            raise ValueError(f"Invalid ns_steps: {ns_steps}")
        if weight_decay < 0.0:
            raise ValueError(f"Invalid weight_decay: {weight_decay}")
        if not (0.0 < min_pace <= 1.0):
            raise ValueError(f"Invalid min_pace: {min_pace}")

        param_list = list(params)
        if not param_list:
            raise ValueError("MuonLoRA received an empty parameter list")

        if isinstance(param_list[0], dict):
            param_groups = param_list
        else:
            unwrapped = [
                p[1] if (isinstance(p, tuple) and len(p) == 2 and isinstance(p[0], str)) else p
                for p in param_list
            ]
            muon_params = [p for p in unwrapped if p.ndim == 2]
            adam_params = [p for p in unwrapped if p.ndim != 2]
            param_groups = []
            if muon_params:
                param_groups.append({"params": muon_params, "use_muon": True})
            if adam_params:
                param_groups.append({"params": adam_params, "use_muon": False})

        defaults = dict(
            lr=lr,
            momentum=momentum,
            nesterov=nesterov,
            ns_steps=ns_steps,
            weight_decay=weight_decay,
            warmup_steps=warmup_steps,
            surge_damping=surge_damping,
            min_pace=min_pace,
            ema_beta=ema_beta,
            adamw_lr=adamw_lr,
            adamw_betas=adamw_betas,
            eps=eps,
        )
        super().__init__(param_groups, defaults)

    @torch.no_grad()
    def step(self, closure=None):
        loss = None
        if closure is not None:
            with torch.enable_grad():
                loss = closure()

        for group in self.param_groups:
            lr = float(group["lr"])
            wd = float(group["weight_decay"])
            eps = float(group["eps"])
            group_muon_flag = group.get("use_muon", None)

            for p in group["params"]:
                if p.grad is None:
                    continue
                grad = p.grad
                if grad.is_sparse:
                    raise RuntimeError("MuonLoRA does not support sparse gradients")

                use_muon = (p.ndim == 2) if group_muon_flag is None else (bool(group_muon_flag) and p.ndim == 2)
                state = self.state[p]

                if use_muon:
                    g_f32 = grad.detach().float()
                    g_norm = float(g_f32.norm().item())
                    if not math.isfinite(g_norm) or g_norm <= 1e-12:
                        continue

                    if len(state) == 0:
                        state["step"] = 0
                        state["momentum_buffer"] = torch.zeros_like(g_f32)
                        state["ema_gnorm"] = g_norm
                        state["mupace_scale"] = 1.0

                    state["step"] += 1
                    step_idx = state["step"]
                    buf: torch.Tensor = state["momentum_buffer"]
                    mom = float(group["momentum"])
                    buf.lerp_(g_f32, 1.0 - mom)
                    g_eff = g_f32.lerp(buf, mom) if group["nesterov"] else buf

                    # Trajectory-adaptive MuPACE pacing: smooth warmup + spike damping on gradient surges
                    warmup_steps = int(group["warmup_steps"])
                    warmup_scale = min(1.0, step_idx / warmup_steps) if warmup_steps > 0 else 1.0
                    ema_gnorm = float(state["ema_gnorm"])
                    surge_ratio = g_norm / (ema_gnorm + eps)
                    surge_damping = float(group["surge_damping"])
                    min_pace = float(group["min_pace"])
                    surge_scale = 1.0 / (1.0 + surge_damping * max(0.0, surge_ratio - 1.0))
                    pace = max(min_pace * warmup_scale, min(1.0, warmup_scale * surge_scale))

                    ema_beta = float(group["ema_beta"])
                    state["ema_gnorm"] = ema_beta * ema_gnorm + (1.0 - ema_beta) * g_norm
                    state["mupace_scale"] = pace

                    u_orth = zeropower_via_newtonschulz5(g_eff, steps=int(group["ns_steps"]), eps=eps)
                    rows, cols = p.shape
                    aspect_scale = math.sqrt(max(1.0, rows / cols))

                    if wd != 0.0:
                        p.mul_(1.0 - lr * pace * wd)
                    p.add_(u_orth.to(dtype=p.dtype), alpha=-lr * pace * aspect_scale)
                else:
                    # Standard decoupled AdamW fallback for 1D biases, norms, and recurrent gate scalars
                    raw_adam_lr = group.get("adamw_lr", None)
                    adam_lr = lr if raw_adam_lr is None else float(raw_adam_lr)
                    beta1, beta2 = group["adamw_betas"]
                    g_f32 = grad.detach().float()
                    if not torch.isfinite(g_f32).all():
                        continue

                    if len(state) == 0:
                        state["step"] = 0
                        state["exp_avg"] = torch.zeros_like(g_f32)
                        state["exp_avg_sq"] = torch.zeros_like(g_f32)

                    state["step"] += 1
                    t = state["step"]
                    exp_avg: torch.Tensor = state["exp_avg"]
                    exp_avg_sq: torch.Tensor = state["exp_avg_sq"]

                    if wd != 0.0:
                        p.mul_(1.0 - adam_lr * wd)

                    exp_avg.lerp_(g_f32, 1.0 - beta1)
                    exp_avg_sq.mul_(beta2).addcmul_(g_f32, g_f32, value=1.0 - beta2)

                    bc1 = 1.0 - beta1**t
                    bc2 = 1.0 - beta2**t
                    step_size = adam_lr / bc1
                    denom = (exp_avg_sq.sqrt() / math.sqrt(bc2)).add_(eps)
                    update = exp_avg / denom
                    p.add_(update.to(dtype=p.dtype), alpha=-step_size)

        return loss


def dequantize_gguf_q4_k_m_block(
    blocks: torch.Tensor | bytes | bytearray,
    out_shape: tuple[int, ...] | None = None,
    dtype: torch.dtype = torch.float32,
) -> torch.Tensor:
    """Bit-exact CPU dequantizer for `llama.cpp` GGUF `Q4_K` (`Q4_K_M`) 144-byte superblocks.

    Layout per 256-weight superblock (`block_q4_K`, 144 bytes):
      - `d`      (`fp16`, 2B): superblock scale multiplier
      - `dmin`   (`fp16`, 2B): superblock min multiplier
      - `scales` (`uint8[12]`, 12B): packed 6-bit sub-block scales `sc[0..7]` and mins `m[0..7]`
      - `qs`     (`uint8[128]`, 128B): 256 unsigned 4-bit nibbles (low nibbles -> even sub-block,
                                       high nibbles -> odd sub-block across 4 chunks of 64 weights)
    """
    if isinstance(blocks, (bytes, bytearray)):
        raw = torch.frombuffer(bytearray(blocks), dtype=torch.uint8).clone()
    elif isinstance(blocks, torch.Tensor):
        raw = blocks.detach().to(device="cpu", dtype=torch.uint8).contiguous().view(-1)
    else:
        raise TypeError(f"Unsupported blocks type: {type(blocks)}")

    if raw.numel() == 0 or raw.numel() % Q4_K_BLOCK_BYTES != 0:
        raise ValueError(
            f"Q4_K buffer byte length must be a positive multiple of {Q4_K_BLOCK_BYTES}, got {raw.numel()}"
        )

    n_blocks = raw.numel() // Q4_K_BLOCK_BYTES
    blk = raw.view(n_blocks, Q4_K_BLOCK_BYTES)

    d = blk[:, 0:2].contiguous().view(torch.float16).squeeze(-1).float()       # (N,)
    dmin = blk[:, 2:4].contiguous().view(torch.float16).squeeze(-1).float()    # (N,)
    sc_raw = blk[:, 4:16]                                                      # (N, 12)
    qs = blk[:, 16:144].view(n_blocks, 4, 32)                                  # (N, 4, 32)

    # Unpack 8 6-bit scales and 8 6-bit mins exactly matching llama.cpp get_scale_min_k4
    sc_lo = sc_raw[:, 0:4] & 0x3F
    m_lo = sc_raw[:, 4:8] & 0x3F
    sc_hi = (sc_raw[:, 8:12] & 0x0F) | ((sc_raw[:, 0:4] >> 6) << 4)
    m_hi = (sc_raw[:, 8:12] >> 4) | ((sc_raw[:, 4:8] >> 6) << 4)

    scales = torch.cat([sc_lo, sc_hi], dim=1).float()                          # (N, 8)
    mins = torch.cat([m_lo, m_hi], dim=1).float()                              # (N, 8)

    eff_scales = (d.unsqueeze(1) * scales).view(n_blocks, 4, 2, 1)             # (N, 4, 2, 1)
    eff_mins = (dmin.unsqueeze(1) * mins).view(n_blocks, 4, 2, 1)              # (N, 4, 2, 1)

    q_low = (qs & 0x0F).float()                                                # (N, 4, 32)
    q_high = (qs >> 4).float()                                                 # (N, 4, 32)
    q_nibbles = torch.stack([q_low, q_high], dim=2)                            # (N, 4, 2, 32)

    weights = (eff_scales * q_nibbles - eff_mins).reshape(n_blocks * QK_K)
    if out_shape is not None:
        expected = math.prod(out_shape)
        if expected != weights.numel():
            raise ValueError(f"Requested out_shape {out_shape} ({expected} elems) != {weights.numel()}")
        weights = weights.view(out_shape)
    return weights.to(dtype=dtype)


def quantize_gguf_q4_k_m_block(W: torch.Tensor) -> torch.Tensor:
    """Reference CPU `Q4_K` superblock quantizer (`[N, 144]` uint8) for QAT grid alignment & testing."""
    flat = W.detach().to(device="cpu", dtype=torch.float32).contiguous().view(-1)
    if flat.numel() == 0 or flat.numel() % QK_K != 0:
        raise ValueError(f"Element count must be a positive multiple of {QK_K}, got {flat.numel()}")

    n_blocks = flat.numel() // QK_K
    sub = flat.view(n_blocks, 8, 32)

    # w ≈ scale * q - min_val, with q in [0..15] and min_val >= 0 (matching llama.cpp asymmetric Q4_K)
    w_min = (-sub.amin(dim=-1)).clamp_min(0.0)                                 # (N, 8)
    w_max = sub.amax(dim=-1)                                                   # (N, 8)
    sub_scale = (w_max + w_min).clamp_min(0.0) / 15.0                          # (N, 8)

    max_scale = sub_scale.amax(dim=-1)                                         # (N,)
    max_min = w_min.amax(dim=-1)                                               # (N,)

    d = (max_scale / 63.0).to(torch.float16)
    dmin = (max_min / 63.0).to(torch.float16)
    d_f = d.float().unsqueeze(1)
    dmin_f = dmin.float().unsqueeze(1)

    sc_q = torch.where(d_f > 0, torch.round(sub_scale / d_f.clamp_min(1e-12)), torch.zeros_like(sub_scale))
    m_q = torch.where(dmin_f > 0, torch.round(w_min / dmin_f.clamp_min(1e-12)), torch.zeros_like(w_min))
    sc_u8 = sc_q.clamp(0, 63).to(torch.uint8)                                  # (N, 8)
    m_u8 = m_q.clamp(0, 63).to(torch.uint8)                                    # (N, 8)

    eff_sc = (d_f * sc_u8.float()).unsqueeze(-1)                               # (N, 8, 1)
    eff_min = (dmin_f * m_u8.float()).unsqueeze(-1)                            # (N, 8, 1)
    q_vals = torch.where(
        eff_sc > 0,
        torch.round((sub + eff_min) / eff_sc.clamp_min(1e-12)),
        torch.zeros_like(sub),
    ).clamp(0, 15).to(torch.uint8)                                             # (N, 8, 32)

    # Pack 12-byte scales array per block
    sc_packed = torch.empty((n_blocks, 12), dtype=torch.uint8)
    sc_packed[:, 0:4] = (sc_u8[:, 0:4] & 0x3F) | ((sc_u8[:, 4:8] >> 4) << 6)
    sc_packed[:, 4:8] = (m_u8[:, 0:4] & 0x3F) | ((m_u8[:, 4:8] >> 4) << 6)
    sc_packed[:, 8:12] = (sc_u8[:, 4:8] & 0x0F) | ((m_u8[:, 4:8] & 0x0F) << 4)

    # Pack 128-byte nibble array per block (4 chunks of 64 weights: low nibble even sub-block, high odd)
    q_chunks = q_vals.view(n_blocks, 4, 2, 32)
    qs_packed = (q_chunks[:, :, 0, :] & 0x0F) | ((q_chunks[:, :, 1, :] & 0x0F) << 4)

    out = torch.empty((n_blocks, Q4_K_BLOCK_BYTES), dtype=torch.uint8)
    out[:, 0:2] = d.view(torch.uint8).unsqueeze(-1) if d.ndim == 0 else d.unsqueeze(-1).view(torch.uint8)
    out[:, 2:4] = dmin.unsqueeze(-1).view(torch.uint8)
    out[:, 4:16] = sc_packed
    out[:, 16:144] = qs_packed.reshape(n_blocks, 128)
    return out


def _thin_svd_cpu(W_cpu: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    """Exact CPU float32 thin SVD using QR pre-reduction for strongly rectangular matrices."""
    m, n = W_cpu.shape
    if m >= 2 * n and m > 512:
        Q, R = torch.linalg.qr(W_cpu, mode="reduced")
        U_r, S, Vh = torch.linalg.svd(R, full_matrices=False)
        return Q @ U_r, S, Vh
    if n >= 2 * m and n > 512:
        Q, R = torch.linalg.qr(W_cpu.T, mode="reduced")
        U_r, S, Vh_r = torch.linalg.svd(R.T, full_matrices=False)
        return U_r, S, Vh_r @ Q.T
    return torch.linalg.svd(W_cpu, full_matrices=False)


def init_milora_from_weight(
    W: torch.Tensor,
    rank: int,
    lora_alpha: float | None = None,
    zero_delta: bool = True,
    return_residual: bool = False,
    min_singular_eps: float = 1e-6,
    dtype: torch.dtype | None = None,
) -> tuple[torch.Tensor, torch.Tensor] | tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    """Initialize `(lora_A, lora_B)` in the minor singular subspace of `W` (`[out_features, in_features]`).

    Extracts the smallest `rank` non-zero singular components of `W` on CPU:
      - When `zero_delta=True` (default, ideal for frozen quantized GGUF inference):
        `lora_A = V_minor` (`[rank, in_features]`, orthonormal rows orthogonal to top singular vectors),
        `lora_B = 0` (`[out_features, rank]`), and `W_residual = W`.
        Forward output at step 0 is 100% identical to frozen `W` with ZERO base-weight mutation!
      - When `zero_delta=False` (classic MiLoRA residual subtraction):
        `scaling * (lora_B @ lora_A) = U_minor @ diag(S_minor) @ V_minor`, and
        `W_residual = W - scaling * (lora_B @ lora_A)` so `W_residual + scaling * B @ A == W`.

    Returns `(lora_A, lora_B)` by default, or `(lora_A, lora_B, W_residual)` when `return_residual=True`.
    """
    if W.ndim != 2:
        raise ValueError(f"Expected 2D weight matrix [out_features, in_features], got {tuple(W.shape)}")
    out_features, in_features = W.shape
    max_rank = min(out_features, in_features)
    if rank < 1 or rank > max_rank:
        raise ValueError(f"Invalid LoRA rank={rank} for weight shape {tuple(W.shape)}")

    out_dtype = W.dtype if (dtype is None and W.is_floating_point()) else (dtype or torch.float32)
    W_cpu = W.detach().to(device="cpu", dtype=torch.float32)
    U, S, Vh = _thin_svd_cpu(W_cpu)

    # Select the smallest `rank` non-zero singular components (avoiding pure zero kernel noise
    # on rank-deficient matrices while staying orthogonal to all principal singular directions).
    top_s = float(S[0].item()) if S.numel() > 0 else 0.0
    tol = max(min_singular_eps, top_s * 1e-6)
    nz_idx = torch.nonzero(S > tol, as_tuple=False).squeeze(-1)

    if nz_idx.numel() >= rank:
        minor_idx = nz_idx[-rank:]
    else:
        # Fallback if effective rank < requested rank: include remaining tail rows of Vh
        minor_idx = torch.arange(max_rank - rank, max_rank, dtype=torch.long)

    V_minor = Vh[minor_idx, :].contiguous()                                    # (rank, in_features)
    U_minor = U[:, minor_idx].contiguous()                                     # (out_features, rank)
    S_minor = S[minor_idx].contiguous()                                        # (rank,)

    scaling = (float(lora_alpha) / float(rank)) if lora_alpha is not None else 1.0
    if scaling <= 0.0:
        raise ValueError(f"LoRA scaling must be positive, got {scaling}")

    if zero_delta:
        lora_A = V_minor.to(dtype=out_dtype)
        lora_B = torch.zeros((out_features, rank), dtype=out_dtype, device="cpu")
        if return_residual:
            return lora_A, lora_B, W_cpu.to(dtype=out_dtype)
        return lora_A, lora_B

    sqrt_s = torch.sqrt(S_minor.clamp_min(0.0) / scaling)
    lora_B_f32 = U_minor * sqrt_s.unsqueeze(0)
    lora_A_f32 = sqrt_s.unsqueeze(1) * V_minor
    W_residual = W_cpu - scaling * (lora_B_f32 @ lora_A_f32)

    lora_A = lora_A_f32.to(dtype=out_dtype)
    lora_B = lora_B_f32.to(dtype=out_dtype)
    if return_residual:
        return lora_A, lora_B, W_residual.to(dtype=out_dtype)
    return lora_A, lora_B


def init_from_reference_weight(
    ref_weight_or_q4k: torch.Tensor | bytes | bytearray,
    rank: int,
    shape: tuple[int, int] | None = None,
    lora_alpha: float | None = None,
    zero_delta: bool = True,
    snap_to_q4_k_grid: bool = False,
    return_residual: bool = False,
    dtype: torch.dtype = torch.float32,
) -> tuple[torch.Tensor, torch.Tensor] | tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    """Initialize MiLoRA `(lora_A, lora_B)` aligned to a GGUF `Q4_K_M` or float reference weight.

    Accepts either:
      1. Raw GGUF `Q4_K` superblock bytes / `uint8` tensor plus `shape=(out_features, in_features)`, or
      2. A floating-point 2D weight matrix (optionally snapped through `Q4_K` quantization-dequantization
         when `snap_to_q4_k_grid=True` so SVD minor directions match `llama-server`'s inference grid).
    """
    if isinstance(ref_weight_or_q4k, (bytes, bytearray)) or (
        isinstance(ref_weight_or_q4k, torch.Tensor) and ref_weight_or_q4k.dtype == torch.uint8
    ):
        if shape is None or len(shape) != 2:
            raise ValueError("shape=(out_features, in_features) is required when passing raw Q4_K blocks")
        W_deq = dequantize_gguf_q4_k_m_block(ref_weight_or_q4k, out_shape=shape, dtype=torch.float32)
    elif isinstance(ref_weight_or_q4k, torch.Tensor):
        W_deq = ref_weight_or_q4k.detach().to(device="cpu", dtype=torch.float32)
        if shape is not None and tuple(W_deq.shape) != tuple(shape):
            W_deq = W_deq.view(shape)
        if snap_to_q4_k_grid and W_deq.numel() % QK_K == 0:
            q_blocks = quantize_gguf_q4_k_m_block(W_deq)
            W_deq = dequantize_gguf_q4_k_m_block(q_blocks, out_shape=tuple(W_deq.shape), dtype=torch.float32)
    else:
        raise TypeError(f"Unsupported reference weight type: {type(ref_weight_or_q4k)}")

    return init_milora_from_weight(
        W_deq,
        rank=rank,
        lora_alpha=lora_alpha,
        zero_delta=zero_delta,
        return_residual=return_residual,
        dtype=dtype,
    )


def locate_error_frontier(token_entropies: torch.Tensor, window: int = 8) -> int:
    """Locate the token index separating the low-entropy mastered prefix from the first error frontier.

    Scans a 1D per-token entropy trace `token_entropies` (`[T]`) using forward sliding windows of
    width `window` anchored against robust running prefix statistics (median + MAD + global window
    contrast) so:
      - isolated 1–2 token spikes inside a mastered prefix are ignored, and
      - the exact onset index `t` of the first sustained high-entropy surge is returned with zero lag.
    """
    h = token_entropies.detach().to(device="cpu", dtype=torch.float32).flatten()
    T = int(h.numel())
    if T <= 1:
        return 0

    w = max(1, min(int(window), T))
    if T <= w:
        diff = float(h.max().item() - h.min().item())
        if diff < 0.05:
            return 0
        thresh = float(h.min().item()) + 0.5 * diff
        hits = torch.nonzero(h >= thresh, as_tuple=False).squeeze(-1)
        return int(hits[0].item()) if hits.numel() > 0 else 0

    # Forward window means: fwd_means[t] = mean(h[t : t + w]) for t in [0 .. T - w]
    csum = torch.zeros(T + 1, dtype=torch.float32)
    csum[1:] = torch.cumsum(h, dim=0)
    num_win = T - w + 1
    fwd_means = (csum[w:] - csum[:num_win]) / float(w)

    fwd_min = float(fwd_means.min().item())
    fwd_max = float(fwd_means.max().item())
    fwd_spread = fwd_max - fwd_min
    if fwd_spread < 0.05:
        return 0

    # Require at least ceil(0.6 * w) elevated tokens in the forward window to reject isolated blips
    min_sustained = max(1, math.ceil(0.6 * w))

    # Check if rollout already starts in the high-entropy surge at token 0
    if float(fwd_means[0].item()) >= fwd_min + 0.75 * fwd_spread and fwd_min < float(fwd_means[0].item()) - 0.2:
        return 0

    for t in range(1, num_win):
        prefix = h[:t]
        prefix_med = float(prefix.median().item())
        prefix_mad = float((prefix - prefix_med).abs().median().item()) * 1.4826
        tau = prefix_med + max(2.5 * prefix_mad, 0.35 * fwd_spread, 0.08)

        # Onset gate (h[t] itself surges) + sustained forward window gate
        if float(h[t].item()) >= tau and float(fwd_means[t].item()) >= tau:
            sustained_cnt = int((h[t : t + w] >= tau).sum().item())
            if sustained_cnt >= min_sustained:
                return t

    # Tail check if an error surge starts inside the final (< window) tokens of a truncated trace
    prefix = h[:num_win]
    prefix_med = float(prefix.median().item())
    prefix_mad = float((prefix - prefix_med).abs().median().item()) * 1.4826
    tail_tau = prefix_med + max(2.5 * prefix_mad, 0.35 * fwd_spread, 0.08)
    for t in range(num_win, T):
        rem = T - t
        if rem >= 2 and float(h[t].item()) >= tail_tau and int((h[t:] >= tail_tau).sum().item()) == rem:
            return t

    # Fallback: argmax of contrast between forward window mean and running prefix mean
    idx_grid = torch.arange(1, num_win, dtype=torch.float32)
    prefix_means = csum[1:num_win] / idx_grid
    jumps = fwd_means[1:] - prefix_means
    best_jump, best_pos = torch.max(jumps, dim=0)
    if float(best_jump.item()) > 0.05:
        return int(best_pos.item()) + 1
    return 0


def build_hindsight_teacher_messages(
    prompt_messages: list[dict],
    failed_trace: str,
    verifier_feedback: str,
    gold_hint: str = "",
) -> list[dict]:
    """Build a privileged hindsight chat prompt so the same 27B model acts as its own OPSD teacher.

    Injects `<hindsight_context>` into the system prompt (creating one at index 0 if absent) without
    mutating `prompt_messages` and while preserving strict Qwen3 `system -> user/assistant` turn
    alternation right up to the final `user` message boundary.
    """
    msgs = [copy.deepcopy(m) for m in prompt_messages]

    sections = [
        "<hindsight_context>",
        "You have privileged hindsight from a prior failed rollout and deterministic verifier check.",
        "Use this diagnostic silently to avoid the exact error below and produce a clean, accurate,",
        "first-principles response to the user. NEVER mention the prior attempt, verifier, or hint.",
        f"<failed_attempt>\n{failed_trace.strip()}\n</failed_attempt>",
        f"<verifier_feedback>\n{verifier_feedback.strip()}\n</verifier_feedback>",
    ]
    if gold_hint and gold_hint.strip():
        sections.append(f"<gold_hint>\n{gold_hint.strip()}\n</gold_hint>")
    sections.append("</hindsight_context>")
    hindsight_block = "\n".join(sections)

    if msgs and msgs[0].get("role") == "system":
        base_sys = str(msgs[0].get("content") or "").rstrip()
        msgs[0]["content"] = f"{base_sys}\n\n{hindsight_block}" if base_sys else hindsight_block
    else:
        msgs.insert(0, {"role": "system", "content": hindsight_block})

    return msgs


def frontiersd_kl_loss(
    student_logprobs: torch.Tensor,
    teacher_logprobs: torch.Tensor,
    frontier_idx: int,
    decay_tau: float = 64.0,
    mask: torch.Tensor | None = None,
    forward_weight: float = 0.5,
    scope: int | None = None,
) -> torch.Tensor:
    """Compute localized forward/reverse-blended KL self-distillation loss at the Error Frontier.

    Supports both:
      1. Categorical log-probability distributions (`[T, V]` or `[B, T, V]`), computing exact blended
         `w_f * KL(teacher || student) + (1 - w_f) * KL(student || teacher)`, AND
      2. Streamed chosen-token log-probabilities (`[T]` or `[B, T]`, matching `train_grpo.py`'s
         `chosen_lp` inside 24 GB VRAM), using exact non-negative Bregman generators:
           - Reverse KL estimator: `exp(Delta) - Delta - 1`
           - Forward KL estimator: `Delta * exp(Delta) - exp(Delta) + 1`
         where `Delta = clamp(teacher_lp - student_lp, -10, 10)`.

    Tokens in `[frontier_idx : frontier_idx + scope]` receive smooth exponential decay weights
    `exp(-(t - frontier_idx) / decay_tau)`, while the mastered prefix `t < frontier_idx` receives
    zero weight so gradient supervision concentrates strictly on pushing the error frontier forward.
    """
    if student_logprobs.shape != teacher_logprobs.shape:
        raise ValueError(
            f"student_logprobs shape {tuple(student_logprobs.shape)} != "
            f"teacher_logprobs shape {tuple(teacher_logprobs.shape)}"
        )
    if decay_tau <= 0.0:
        raise ValueError(f"decay_tau must be > 0, got {decay_tau}")
    if not (0.0 <= forward_weight <= 1.0):
        raise ValueError(f"forward_weight must be in [0, 1], got {forward_weight}")

    ndim = student_logprobs.ndim
    if ndim not in (1, 2, 3):
        raise ValueError(f"Expected 1D, 2D, or 3D logprobs tensor, got shape {tuple(student_logprobs.shape)}")

    # Distinguish categorical [T, V] / [B, T, V] from streamed chosen-token [T] / [B, T]
    if ndim == 3:
        is_categorical = True
    elif ndim == 1:
        is_categorical = False
    else:
        if mask is not None and mask.ndim == 2 and mask.shape == student_logprobs.shape:
            is_categorical = False
        elif mask is not None and mask.ndim == 1 and mask.shape[0] == student_logprobs.shape[0]:
            is_categorical = True
        else:
            with torch.no_grad():
                lse_err = float(torch.logsumexp(student_logprobs.float(), dim=-1).abs().max().item())
            is_categorical = lse_err < 0.05

    s_lp = student_logprobs.float()
    t_lp = teacher_logprobs.detach().float()

    if is_categorical:
        # Ensure normalized log-probabilities along vocab dimension (-1) for numerical safety
        s_norm = F.log_softmax(s_lp, dim=-1)
        t_norm = F.log_softmax(t_lp, dim=-1)
        fwd_kl = F.kl_div(s_norm, t_norm, reduction="none", log_target=True).sum(dim=-1)
        rev_kl = F.kl_div(t_norm, s_norm, reduction="none", log_target=True).sum(dim=-1)
        token_kl = forward_weight * fwd_kl + (1.0 - forward_weight) * rev_kl   # [T] or [B, T]
    else:
        delta = (t_lp - s_lp).clamp(-10.0, 10.0)
        exp_delta = torch.exp(delta)
        rev_kl = exp_delta - delta - 1.0
        fwd_kl = delta * exp_delta - exp_delta + 1.0
        token_kl = forward_weight * fwd_kl + (1.0 - forward_weight) * rev_kl   # [T] or [B, T]

    seq_len = int(token_kl.shape[-1])
    if seq_len == 0:
        return student_logprobs.sum() * 0.0

    f_idx = max(0, min(int(frontier_idx), seq_len))
    win_scope = max(1, int(round(3.0 * decay_tau))) if scope is None else max(0, int(scope))
    end_idx = min(seq_len, f_idx + win_scope)

    pos = torch.arange(seq_len, device=student_logprobs.device, dtype=torch.float32)
    in_window = (pos >= f_idx) & (pos < end_idx)
    rel_pos = (pos - float(f_idx)).clamp_min(0.0)
    weights = torch.where(in_window, torch.exp(-rel_pos / float(decay_tau)), torch.zeros_like(pos))

    if token_kl.ndim == 2:
        weights = weights.unsqueeze(0).expand_as(token_kl)

    if mask is not None:
        mask_f = mask.to(device=student_logprobs.device, dtype=torch.float32)
        if mask_f.shape != weights.shape:
            mask_f = mask_f.expand_as(weights)
        weights = weights * mask_f

    w_sum = weights.sum()
    if float(w_sum.detach().item()) <= 1e-12:
        return student_logprobs.sum() * 0.0

    return (token_kl * weights).sum() / w_sum.clamp_min(1e-8)
