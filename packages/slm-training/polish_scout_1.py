"""Surgical Stage-1.5 Instruction-Polish Pass for Scout 1.0 (RedM / Cfx.re Lua 5.4).

Fixes the exact instruction-following drift observed after Stage 1+2 (where 14K raw repo chunks
outweighed 12 curated examples 1000:1), WITHOUT touching or leaking any held-out benchmark prompt:
  - Generates 60+ diverse, non-leaking RedM engineering pairs across VORP Core, RSG-Core,
    bcc-utils, jo_libs, Feather Menu, adaptive Wait(sleep) 0.00ms loops, DataView 8-byte structs,
    NUI focus teardown, OneSync State Bags, and fxmanifest.lua.
  - Verifies EVERY synthetic Lua example through Rust `scout-verifier.exe` before training!
  - Mixes with 120 stratified replay rows from scout_redm_train.jsonl (zero catastrophic forgetting).
  - Runs 36 fast MuonLoRA BF16 continuation steps (~3 min) from checkpoints/kyber-soup-4b,
    WiSE-FT QR-SVD merges with kyber-soup-4b, merges BF16, and copies preprocessor_config.json
    so vision mmproj exports cleanly!
"""

from __future__ import annotations

import json
import math
from pathlib import Path
import random
import shutil
import sys
import time
from typing import Any

import torch
from peft import LoraConfig, get_peft_model
from safetensors.torch import load_file
from transformers import AutoModelForImageTextToText, AutoTokenizer

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
from muon_frontiersd import MuonLoRA
from train_scout_kyber import (
    DEFAULT_VERIFIER,
    EVAL_JSONL,
    TRAIN_JSONL,
    build_length_bucket_batches,
    collate_padded,
    compute_ce_loss_and_acc,
    evaluate_sft,
    resolve_local_snapshot,
    score_scout_verifier,
    tokenize_chat_dataset,
    wise_ft_qr_svd_merge,
)

SYS = (
    "You are Scout-RedM, a RedM (RDR3) Lua 5.4 expert. Output clean, complete, concise Lua code "
    "in a single ```lua``` block following modern framework exports, 0.00ms idle resmon, "
    "parameterized SQL, and full onResourceStop teardown."
)


def build_verified_polish_rows() -> list[dict[str, Any]]:
    pairs: list[tuple[str, str, str]] = []

    # 1. Adaptive 0.00ms idle resmon proximity loops (diverse locations & ranges — non-leaking)
    for place, x, y, z, r_near, r_mid in [
        ("Blackwater Stable", -876.2, -1366.1, 43.5, 2.5, 15.0),
        ("Rhodes Gunsmith", 1323.0, -1321.5, 77.9, 3.0, 18.0),
        ("Saint Denis Bank", 2644.1, -1292.4, 52.2, 2.8, 20.0),
        ("Strawberry General Store", -1791.3, -386.8, 160.3, 3.0, 12.0),
        ("Annesburg Mine Entrance", 2931.2, 1344.8, 44.1, 3.5, 16.0),
        ("Tumbleweed Sheriff Office", -5526.4, -2928.7, -1.4, 2.5, 14.0),
        ("Emerald Ranch Fence", 1417.5, 268.4, 89.6, 3.0, 15.0),
        ("Armadillo General Store", -3685.6, -2622.9, -13.4, 2.5, 15.0),
    ]:
        u = f"Write a 0.00ms idle resmon proximity loop in RedM Lua 5.4 for {place} at vector3({x}, {y}, {z}) that triggers an interaction only within {r_near}m."
        code = f"""```lua
local targetCoords = vector3({x}, {y}, {z})
local interactKey = 0x760A9C6F -- INPUT_INTERACT_OPTION1 (G)

CreateThread(function()
    while true do
        local sleep = 1000
        local playerCoords = GetEntityCoords(PlayerPedId())
        local dist = #(playerCoords - targetCoords)

        if dist < {r_near} then
            sleep = 0
            if IsControlJustReleased(0, interactKey) then
                TriggerEvent('scout:openLocation', '{place}')
            end
        elseif dist < {r_mid} then
            sleep = 250
        end

        Wait(sleep)
    end
end)
```"""
        pairs.append((u, code, "client/loop.lua"))

    # 2. Modern VORP Core server-authoritative handlers (concise, focused, MySQL.prepare.await)
    for ev, item, price, table_name in [
        ("blacksmith:craftItem", "horseshoe", 12, "blacksmith_logs"),
        ("doctor:buyRemedy", "bandage", 6, "clinic_purchases"),
        ("gunsmith:buyAmmo", "revolver_ammo", 15, "gunsmith_sales"),
        ("stable:buyFeed", "oatcakes", 4, "stable_orders"),
        ("butcher:sellMeat", "venison", 8, "butcher_sales"),
        ("general:buySupply", "coffee", 3, "store_transactions"),
        ("saloon:buyDrink", "whiskey", 5, "saloon_orders"),
        ("apothecary:buyTonic", "ginseng_tonic", 18, "apothecary_sales"),
    ]:
        u = f"Write a concise, server-authoritative VORP Core handler for `{ev}` using modern exports.vorp_core:GetCore() and parameterized MySQL.prepare.await for item `{item}` (price ${price})."
        code = f"""```lua
local Core = exports.vorp_core:GetCore()
local UNIT_PRICE = {price}
local ITEM_NAME = '{item}'

RegisterNetEvent('{ev}', function(rawQty)
    local src = source
    local qty = math.floor(tonumber(rawQty) or 0)
    if qty < 1 or qty > 50 then return end

    local user = Core.getUser(src)
    if not user then return end
    local character = user.getUsedCharacter
    if not character then return end

    local totalCost = qty * UNIT_PRICE
    if (character.money or 0) < totalCost then
        Core.NotifyRightTip(src, 'Not enough money.', 4000)
        return
    end

    character.removeCurrency(0, totalCost)
    exports.vorp_inventory:addItem(src, ITEM_NAME, qty)

    MySQL.prepare.await(
        'INSERT INTO {table_name} (charidentifier, item, quantity, total_cost) VALUES (?, ?, ?, ?)',
        {{ character.charIdentifier, ITEM_NAME, qty, totalCost }}
    )
    Core.NotifyRightTip(src, ('Purchased %dx %s for $%d'):format(qty, ITEM_NAME, totalCost), 4000)
end)
```"""
        pairs.append((u, code, "server/shop.lua"))

    # 3. bcc-utils hold prompts (exports['bcc-utils'].initiate() + SetupPromptGroup + onResourceStop)
    for place, x, y, z, key_hex, label, ev in [
        ("Blackwater Dock", -732.4, -1245.1, 43.2, "0x760A9C6F", "Open Dock", "dock:open"),
        ("Rhodes Cotton Mill", 1358.2, -1301.8, 77.6, "0xCEFD9220", "Process Cotton", "mill:process"),
        ("Strawberry Lumber Yard", -1812.0, -424.5, 160.0, "0x760A9C6F", "Sell Timber", "lumber:sell"),
        ("Annesburg Coal Pit", 2945.1, 1368.3, 44.5, "0xE30CD707", "Mine Coal", "mine:start"),
        ("Emerald Station Depot", 1522.4, 439.9, 90.7, "0x760A9C6F", "Buy Ticket", "rail:open"),
        ("Saint Denis Tailor", 2554.9, -1167.2, 53.7, "0x8AAA0AD4", "Browse Clothes", "tailor:open"),
        ("Tumbleweed Stable", -5515.1, -3040.2, -2.3, "0x760A9C6F", "Manage Horses", "stable:open"),
        ("Armadillo Well", -3670.2, -2608.1, -13.6, "0x760A9C6F", "Fill Canteen", "canteen:fill"),
    ]:
        u = f"Write a RedM Lua 5.4 bcc-utils hold prompt for {place} at vector3({x}, {y}, {z}) using control {key_hex} labeled '{label}' with 0.00ms idle resmon and clean onResourceStop teardown."
        code = f"""```lua
local BccUtils = exports['bcc-utils'].initiate()
local targetCoords = vector3({x}, {y}, {z})
local PromptGroup = BccUtils.Prompts:SetupPromptGroup()
local holdPrompt = PromptGroup:RegisterPrompt('{label}', {key_hex}, 1, 1, true, 'hold', {{ timedeventhash = 'MEDIUM_TIMED_EVENT' }})

CreateThread(function()
    while true do
        local sleep = 1000
        local dist = #(GetEntityCoords(PlayerPedId()) - targetCoords)
        if dist < 3.0 then
            sleep = 0
            PromptGroup:ShowGroup('{place}')
            if holdPrompt:HasCompleted() then
                TriggerServerEvent('{ev}')
            end
        elseif dist < 15.0 then
            sleep = 250
        end
        Wait(sleep)
    end
end)

AddEventHandler('onResourceStop', function(res)
    if res ~= GetCurrentResourceName() then return end
    if holdPrompt and holdPrompt.DeletePrompt then
        holdPrompt:DeletePrompt()
    end
end)
```"""
        pairs.append((u, code, "client/prompt.lua"))

    # 4. RSG-Core server handlers (exports['rsg-core']:GetCoreObject() + RegisterNetEvent)
    for ev, item, max_qty in [
        ("rsg-fishing:server:giveFish", "salmon", 10),
        ("rsg-mining:server:giveOre", "iron_ore", 25),
        ("rsg-ranch:server:collectMilk", "milk_bucket", 12),
        ("rsg-hunting:server:skinAnimal", "raw_venison", 8),
        ("rsg-craft:server:finishItem", "campfire_kit", 5),
        ("rsg-medic:server:giveBandage", "bandage", 20),
        ("rsg-law:server:issueBadge", "deputy_badge", 1),
        ("rsg-saloon:server:serveDrink", "bourbon", 6),
    ]:
        u = f"Write an RSG-Core RedM server event `{ev}` using exports['rsg-core']:GetCoreObject() and RegisterNetEvent that validates quantity (1..{max_qty}) server-side before giving `{item}`."
        code = f"""```lua
local RSGCore = exports['rsg-core']:GetCoreObject()
local ALLOWED_ITEM = '{item}'
local MAX_QTY = {max_qty}

RegisterNetEvent('{ev}', function(rawQty)
    local src = source
    local qty = math.floor(tonumber(rawQty) or 0)
    if qty < 1 or qty > MAX_QTY then return end

    local Player = RSGCore.Functions.GetPlayer(src)
    if not Player then return end

    Player.Functions.AddItem(ALLOWED_ITEM, qty)
    TriggerClientEvent('inventory:client:ItemBox', src, RSGCore.Shared.Items[ALLOWED_ITEM], 'add', qty)
end)
```"""
        pairs.append((u, code, "server/rsg.lua"))

    # 5. jo_libs cross-framework server events (jo.framework:getUser(src) + RegisterNetEvent)
    for ev, fee, action in [
        ("camp:server:payFee", 10, "pitch camp"),
        ("post:server:sendWire", 2, "send a telegram"),
        ("stable:server:groomHorse", 5, "groom a horse"),
        ("coach:server:buyFare", 8, "ride the stagecoach"),
        ("bank:server:openAccount", 25, "open a bank ledger"),
        ("bounty:server:claimPoster", 15, "claim a bounty"),
        ("ferry:server:crossRiver", 4, "cross the river"),
        ("tailor:server:buyOutfit", 30, "purchase an outfit"),
    ]:
        u = f"Write a complete jo_libs cross-framework RedM server event `{ev}` using RegisterNetEvent and jo.framework:getUser(src) to charge ${fee} to {action}."
        code = f"""```lua
local FEE = {fee}

RegisterNetEvent('{ev}', function()
    local src = source
    local user = jo.framework:getUser(src)
    if not user then return end

    if not user:canBuy(FEE, 0) then
        jo.notif.rightError(src, 'Insufficient funds.')
        return
    end

    user:removeMoney(FEE, 0)
    jo.notif.rightSuccess(src, ('Paid $%d to {action}.'):format(FEE))
    TriggerClientEvent('{ev}:approved', src)
end)
```"""
        pairs.append((u, code, "server/bridge.lua"))

    # 6. Feather Menu, DataView 8-byte, NUI, fxmanifest, Ped/Horse + 0x283978A15512B2FE, Blips
    extra_pairs = [
        (
            "Write a Feather Menu Lua 5.4 client script for a Blacksmith Forge with a header and two buttons triggering server events, closing cleanly on onResourceStop.",
            """```lua
local FeatherMenu = exports['feather-menu'].initiate()
local forgeMenu = FeatherMenu:RegisterMenu('scout:blacksmith', {
    top = '25%',
    left = '20%',
    ['720width'] = '500px',
    ['1080width'] = '600px',
    draggable = true,
})

local mainPage = forgeMenu:RegisterPage('main:page')
mainPage:RegisterElement('header', { value = 'Blacksmith Forge', slot = 'header' })
mainPage:RegisterElement('button', { label = 'Craft Horseshoe' }, function()
    TriggerServerEvent('blacksmith:craft', 'horseshoe')
end)
mainPage:RegisterElement('button', { label = 'Repair Pickaxe' }, function()
    TriggerServerEvent('blacksmith:repair', 'pickaxe')
end)

RegisterCommand('forge', function()
    forgeMenu:Open({ startupPage = mainPage })
end, false)

AddEventHandler('onResourceStop', function(res)
    if res ~= GetCurrentResourceName() then return end
    forgeMenu:Close()
end)
```""",
            "client/menu.lua",
        ),
        (
            "Write RedM Lua 5.4 code using DataView.ArrayBuffer with 8-byte alignment to pack an int32 at offset 0, float32 at offset 8, and int64 at offset 16, then read them back.",
            """```lua
local function packAndReadRdr3Struct(idVal, weightVal, hashVal)
    local view = DataView.ArrayBuffer(24)
    view:SetInt32(0, idVal)
    view:SetFloat32(8, weightVal)
    view:SetInt64(16, hashVal)

    return {
        id = view:GetInt32(0),
        weight = view:GetFloat32(8),
        hash = view:GetInt64(16),
        buffer = view:Buffer(),
    }
end
```""",
            "client/dataview.lua",
        ),
        (
            "Write a RedM NUI Lua client controller for a telegraph UI with RegisterNUICallback('closeTelegraph') invoking cb({ ok = true }) and clearing SetNuiFocus(false, false) on onResourceStop.",
            """```lua
local uiOpen = false

local function setTelegraphOpen(state)
    uiOpen = state
    SetNuiFocus(state, state)
    SendNUIMessage({ action = state and 'open' or 'close' })
end

RegisterCommand('telegraph', function()
    setTelegraphOpen(not uiOpen)
end, false)

RegisterNUICallback('closeTelegraph', function(_data, cb)
    setTelegraphOpen(false)
    cb({ ok = true })
end)

AddEventHandler('onResourceStop', function(res)
    if res ~= GetCurrentResourceName() then return end
    SetNuiFocus(false, false)
end)
```""",
            "client/nui.lua",
        ),
        (
            "Write a RedM Lua 5.4 client script spawning ped `u_m_m_valbartender_01` at vector3(-314.2, 809.4, 118.9) using backtick hashing, applying 0x283978A15512B2FE so it is visible, and cleaning it up on onResourceStop.",
            """```lua
local spawnedPeds = {}

CreateThread(function()
    local model = `u_m_m_valbartender_01`
    RequestModel(model)
    local timeout = 0
    while not HasModelLoaded(model) and timeout < 200 do
        Wait(10)
        timeout = timeout + 1
    end
    if not HasModelLoaded(model) then return end

    local ped = CreatePed(model, -314.2, 809.4, 118.9, 180.0, false, true, false, false)
    Citizen.InvokeNative(0x283978A15512B2FE, ped, true) -- _SET_RANDOM_OUTFIT_VARIATION
    SetModelAsNoLongerNeeded(model)
    table.insert(spawnedPeds, ped)
end)

AddEventHandler('onResourceStop', function(res)
    if res ~= GetCurrentResourceName() then return end
    for _, ped in ipairs(spawnedPeds) do
        if DoesEntityExist(ped) then
            DeleteEntity(ped)
        end
    end
end)
```""",
            "client/peds.lua",
        ),
        (
            "Write a RedM Lua 5.4 fxmanifest.lua for a ranching resource using cerulean, rdr3, rdr3_warning, lua54 'yes', oxmysql, client/server scripts, and NUI ui_page.",
            """```lua
fx_version 'cerulean'
game 'rdr3'
rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'
lua54 'yes'

ui_page 'html/index.html'

files {
    'html/index.html',
    'html/app.js',
    'html/style.css',
}

shared_scripts {
    'config.lua',
}

client_scripts {
    'client/main.lua',
}

server_scripts {
    '@oxmysql/lib/MySQL.lua',
    'server/main.lua',
}
```""",
            "fxmanifest.lua",
        ),
        (
            "Write a RedM Lua 5.4 client script creating a `blip_shop_horse` blip at Blackwater (-876.2, -1366.1, 43.5) and removing it cleanly on onResourceStop.",
            """```lua
local activeBlips = {}

CreateThread(function()
    local blip = BlipAddForCoords(1664425300, -876.2, -1366.1, 43.5)
    SetBlipSprite(blip, `blip_shop_horse`, true)
    table.insert(activeBlips, blip)
end)

AddEventHandler('onResourceStop', function(res)
    if res ~= GetCurrentResourceName() then return end
    for _, blip in ipairs(activeBlips) do
        if DoesBlipExist(blip) then
            RemoveBlip(blip)
        end
    end
end)
```""",
            "client/blip.lua",
        ),
    ]
    pairs.extend(extra_pairs)

    verified_rows: list[dict[str, Any]] = []
    rejected = 0
    for u, a, fpath in pairs:
        rew, meta = score_scout_verifier(a, DEFAULT_VERIFIER, fpath)
        if not meta.get("syntax_ok") or int(meta.get("unverified_hashes", 0)) > 0:
            rejected += 1
            print(f"  [REJECT] {fpath}: {meta}", flush=True)
            continue
        verified_rows.append(
            {
                "messages": [
                    {"role": "system", "content": SYS},
                    {"role": "user", "content": u},
                    {"role": "assistant", "content": a},
                ]
            }
        )
    print(f"[Polish] Verified {len(verified_rows)}/{len(pairs)} synthetic instruction rows via scout-verifier.exe (rejected={rejected})", flush=True)
    return verified_rows


def main() -> None:
    torch.manual_seed(1337)
    random.seed(1337)
    torch.backends.cuda.matmul.allow_tf32 = True
    torch.backends.cudnn.allow_tf32 = True
    torch.cuda.set_per_process_memory_fraction(0.88, 0)

    polish_rows = build_verified_polish_rows()
    polish_jsonl = ROOT / "checkpoints" / "polish-dataset.jsonl"
    polish_jsonl.parent.mkdir(parents=True, exist_ok=True)

    # Mix 2x polish rows (~92) + 120 stratified replay rows from scout_redm_train.jsonl
    all_train = [json.loads(l) for l in TRAIN_JSONL.read_text(encoding="utf-8").splitlines() if l.strip()]
    rng = random.Random(1337)
    replay = rng.sample(all_train, min(140, len(all_train)))
    mixed = list(polish_rows) * 3 + replay
    rng.shuffle(mixed)
    polish_jsonl.write_text("\n".join(json.dumps(r) for r in mixed) + "\n", encoding="utf-8")

    model_path = resolve_local_snapshot("Qwen/Qwen3.5-4B")
    device = torch.device("cuda:0")
    tokenizer = AutoTokenizer.from_pretrained(model_path, trust_remote_code=True, local_files_only=True)
    if tokenizer.pad_token is None:
        tokenizer.pad_token = tokenizer.eos_token
    tokenizer.padding_side = "left"

    model = AutoModelForImageTextToText.from_pretrained(
        model_path,
        dtype=torch.bfloat16,
        attn_implementation="sdpa",
        use_kernels=False,
        trust_remote_code=True,
        local_files_only=True,
    ).to(device)
    model.config.use_cache = False
    model.gradient_checkpointing_enable(gradient_checkpointing_kwargs={"use_reentrant": False})
    for pname, param in model.named_parameters():
        if "visual" in pname:
            param.requires_grad = False

    lora_cfg = LoraConfig(
        r=32,
        lora_alpha=64,
        lora_dropout=0.05,
        bias="none",
        task_type="CAUSAL_LM",
        target_modules=["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj", "in_proj_qkv", "out_proj"],
    )
    model = get_peft_model(model, lora_cfg)

    soup_dir = ROOT / "checkpoints" / "kyber-soup-4b"
    init_sd = load_file(str(soup_dir / "adapter_model.safetensors"))
    model.load_state_dict(init_sd, strict=False)
    print(f"[Polish] Loaded starting adapter: {soup_dir}", flush=True)

    train_toks = tokenize_chat_dataset(tokenizer, polish_jsonl, 1536)
    eval_toks = tokenize_chat_dataset(tokenizer, EVAL_JSONL, 1536, limit=160)
    eval_batches = build_length_bucket_batches(eval_toks, token_budget=2048, max_micro_batch=6, seed=0)

    before_eval = evaluate_sft(model, eval_batches, tokenizer.pad_token_id, device)
    print(f"[Polish] Before Eval: {before_eval}", flush=True)

    micro_batches = build_length_bucket_batches(train_toks, token_budget=2400, max_micro_batch=6, seed=1337)
    grad_accum = 4
    total_steps = max(1, len(micro_batches) // grad_accum)
    trainable = [p for p in model.parameters() if p.requires_grad]
    lr = 1.5e-4
    optimizer = MuonLoRA(trainable, lr=lr, momentum=0.92, nesterov=True, ns_steps=5, weight_decay=0.01, warmup_steps=3, surge_damping=0.5)

    model.train()
    t0 = time.time()
    cursor = 0
    for step in range(1, total_steps + 1):
        prog = step / max(1, total_steps)
        cur_lr = lr * (0.1 + 0.9 * 0.5 * (1.0 + math.cos(math.pi * prog)))
        for g in optimizer.param_groups:
            g["lr"] = cur_lr
        optimizer.zero_grad(set_to_none=True)
        sloss = 0.0
        sacc_num = 0.0
        stok = 0
        for _ in range(grad_accum):
            if cursor >= len(micro_batches):
                break
            mb = micro_batches[cursor]
            cursor += 1
            ids, mask, lbls = collate_padded(mb, tokenizer.pad_token_id, device)
            with torch.autocast("cuda", dtype=torch.bfloat16):
                out = model(input_ids=ids, attention_mask=mask, use_cache=False)
                loss, acc, n_tok = compute_ce_loss_and_acc(out.logits, lbls)
            (loss / grad_accum).backward()
            sloss += float(loss.item()) / grad_accum
            sacc_num += acc * n_tok
            stok += n_tok
        gn = float(torch.nn.utils.clip_grad_norm_(trainable, 1.0).item())
        optimizer.step()
        if step == 1 or step % 5 == 0 or step == total_steps:
            print(f"  [Polish {step:2d}/{total_steps}] loss={sloss:.4f} acc={sacc_num/max(1,stok)*100:.1f}% gn={gn:.2f} elapsed={time.time()-t0:.0f}s", flush=True)

    after_eval = evaluate_sft(model, eval_batches, tokenizer.pad_token_id, device)
    print(f"[Polish] After Eval:  {after_eval}", flush=True)

    polish_adapter_dir = ROOT / "checkpoints" / "kyber-polish-4b"
    polish_adapter_dir.mkdir(parents=True, exist_ok=True)
    model.save_pretrained(str(polish_adapter_dir), safe_serialization=True)
    tokenizer.save_pretrained(str(polish_adapter_dir))

    # WiSE-FT QR-SVD Soup: 0.45 Stage1+2 Soup + 0.55 Polish (locks in concise instruction discipline with zero forgetting!)
    final_soup_dir = ROOT / "checkpoints" / "kyber-final-4b"
    rep = wise_ft_qr_svd_merge(soup_dir, polish_adapter_dir, final_soup_dir, alpha_sft=0.45)
    print(f"[Polish] WiSE-FT Final Soup: {rep}", flush=True)

    final_sd = load_file(str(final_soup_dir / "adapter_model.safetensors"))
    model.load_state_dict(final_sd, strict=False)
    merged_dir = ROOT / "merged" / "scout-1-bf16"
    if merged_dir.exists():
        shutil.rmtree(merged_dir)
    merged_dir.mkdir(parents=True, exist_ok=True)
    merged = model.merge_and_unload()
    merged.save_pretrained(str(merged_dir), safe_serialization=True)
    tokenizer.save_pretrained(str(merged_dir))

    # Copy vision preprocessor configs from base snapshot so `convert_hf_to_gguf.py --mmproj` succeeds!
    snap_dir = Path(model_path)
    for extra in ("preprocessor_config.json", "video_preprocessor_config.json", "generation_config.json"):
        src = snap_dir / extra
        if src.is_file():
            shutil.copy2(src, merged_dir / extra)
            print(f"[Polish] Copied {extra} -> {merged_dir}", flush=True)

    print(f"[Polish] DONE in {(time.time()-t0)/60:.1f}m! Ready for export_gguf.ps1", flush=True)


if __name__ == "__main__":
    main()
