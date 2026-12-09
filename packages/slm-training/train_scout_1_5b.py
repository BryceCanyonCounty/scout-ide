"""
Scout-RedM 1.5B — Unsloth QLoRA Fine-Tuning & Q4_K_M GGUF Export Recipe
Trains a hyper-focused ~1.0 GB offline RedM (RDR3) & Cfx.re Lua 5.4 model
for Scout IDE's built-in local SLM sidecar.

Pipeline:
  1. node packages/slm-training/fetch_redm_corpus.mjs   # Pull 25+ RedM repos & rdr3_discoveries
  2. node packages/slm-training/build_dataset.mjs       # Build train/eval JSONL (RedLookup + corpus + FIM)
  3. python packages/slm-training/train_scout_1_5b.py   # Train QLoRA & export scout-redm-1.5b-q4_k_m.gguf
"""
import os
import shutil
from pathlib import Path
from datasets import load_dataset
from unsloth import FastLanguageModel
from trl import SFTTrainer
from transformers import TrainingArguments

BASE_MODEL = os.environ.get("SCOUT_BASE_MODEL", "unsloth/Qwen2.5-Coder-1.5B-Instruct-bnb-4bit")
TRAIN_PATH = "packages/slm-training/scout_redm_train.jsonl"
EVAL_PATH = "packages/slm-training/scout_redm_eval.jsonl"
OUT_GGUF_DIR = Path("src-tauri/binaries")
LOCAL_APP_MODELS = Path(os.environ.get("LOCALAPPDATA", ".")) / "scout-ide" / "models"


def main():
    model, tokenizer = FastLanguageModel.from_pretrained(
        model_name=BASE_MODEL,
        max_seq_length=4096,
        dtype=None,
        load_in_4bit=True,
    )

    model = FastLanguageModel.get_peft_model(
        model,
        r=32,
        target_modules=[
            "q_proj",
            "k_proj",
            "v_proj",
            "o_proj",
            "gate_proj",
            "up_proj",
            "down_proj",
        ],
        lora_alpha=32,
        lora_dropout=0,
        bias="none",
        use_gradient_checkpointing="unsloth",
        random_state=42,
    )

    ds = load_dataset(
        "json",
        data_files={"train": TRAIN_PATH, "eval": EVAL_PATH},
    )

    def format_chat(batch):
        texts = [
            tokenizer.apply_chat_template(
                msgs, tokenize=False, add_generation_prompt=False
            )
            for msgs in batch["messages"]
        ]
        return {"text": texts}

    ds = ds.map(format_chat, batched=True)

    trainer = SFTTrainer(
        model=model,
        tokenizer=tokenizer,
        train_dataset=ds["train"],
        eval_dataset=ds["eval"],
        dataset_text_field="text",
        max_seq_length=4096,
        packing=True,
        args=TrainingArguments(
            per_device_train_batch_size=4,
            gradient_accumulation_steps=4,
            warmup_ratio=0.05,
            num_train_epochs=3,
            learning_rate=2e-4,
            lr_scheduler_type="cosine",
            bf16=True,
            logging_steps=10,
            eval_strategy="steps",
            eval_steps=200,
            save_strategy="steps",
            save_steps=200,
            output_dir="packages/slm-training/checkpoints",
            optim="adamw_8bit",
        ),
    )

    trainer.train()

    OUT_GGUF_DIR.mkdir(parents=True, exist_ok=True)
    model.save_pretrained_gguf(
        str(OUT_GGUF_DIR),
        tokenizer,
        quantization_method="q4_k_m",
    )

    # Rename exported GGUF to canonical Scout IDE filename and copy into %LOCALAPPDATA%\scout-ide\models
    ggufs = sorted(OUT_GGUF_DIR.glob("*.gguf"), key=lambda p: p.stat().st_mtime, reverse=True)
    if ggufs:
        canonical = OUT_GGUF_DIR / "scout-redm-1.5b-q4_k_m.gguf"
        if ggufs[0] != canonical:
            shutil.move(str(ggufs[0]), str(canonical))
        LOCAL_APP_MODELS.mkdir(parents=True, exist_ok=True)
        shutil.copy2(str(canonical), str(LOCAL_APP_MODELS / canonical.name))
        print(f"[Scout RedM SLM] Ready at {canonical} and {LOCAL_APP_MODELS / canonical.name}")


if __name__ == "__main__":
    main()
