"""Fine-tune a small chat model with LoRA (Unsloth) for Saraswati's Lab.

Run by the job supervisor:  python train.py --config <job>/config.json

What it does, in order:
  1. checks the GPU and applies the job's memory limit
  2. loads the base model
  3. answers a few test prompts with the base model (the "before")
  4. trains LoRA adapters on the dataset, printing the loss at every step
  5. answers the same prompts with the tuned model (the "after")
  6. saves the adapter and a merged copy of the model (safetensors)
  7. writes result.json: settings, loss, timings, and the before/after answers

Converting the merged model to GGUF and adding it to Saraswati are later steps of the same job.
The example this follows is Unsloth's own (docs/research/lab.md, section C).
"""

from __future__ import annotations

import argparse
import json
import os
import time
from pathlib import Path

# Before unsloth is imported: nothing is reported anywhere, and no experiment trackers.
os.environ.setdefault("UNSLOTH_DISABLE_STATISTICS", "1")
os.environ.setdefault("HF_HUB_DISABLE_TELEMETRY", "1")
os.environ.setdefault("DO_NOT_TRACK", "1")
os.environ.setdefault("WANDB_DISABLED", "true")
os.environ.setdefault("WANDB_MODE", "disabled")
os.environ.setdefault("TOKENIZERS_PARALLELISM", "false")

from saraswati_lab import apply_gpu_cap, emit, peak_gpu_mib, say, use_utf8_output, write_result


def load_config(path: Path) -> dict:
    config = json.loads(path.read_text(encoding="utf-8-sig"))
    for key in ("base", "dataset", "output_dir"):
        if not config.get(key):
            raise SystemExit(f"the config has no `{key}`")
    return config


def read_examples(path: Path) -> list[list[dict]]:
    """The dataset was already validated by Saraswati; this only reads it."""
    examples = []
    with path.open(encoding="utf-8-sig") as handle:
        for line in handle:
            line = line.strip()
            if line:
                examples.append(json.loads(line)["messages"])
    if not examples:
        raise SystemExit(f"{path} has no examples")
    return examples


def training_text(tokenizer, messages: list[dict], thinking: bool) -> str:
    """One example as the exact text the model will later be prompted with, plus its answer.

    The prompt part is built the same way as at inference (with the generation prompt), so what
    the model learns to continue is what it will really be given.
    """
    full = tokenizer.apply_chat_template(messages, tokenize=False, add_generation_prompt=False, enable_thinking=thinking)
    prompt = tokenizer.apply_chat_template(messages[:-1], tokenize=False, add_generation_prompt=True, enable_thinking=thinking)
    answer = messages[-1]["content"]
    at = full.rfind(answer)
    ending = full[at + len(answer):] if at >= 0 else (getattr(tokenizer, "eos_token", None) or "")
    return prompt + answer + ending


def response_markers(sample_text: str) -> tuple[str, str] | None:
    """The strings that open a user turn and an assistant turn, for the chat formats we know."""
    if "<|im_start|>assistant\n" in sample_text:
        return "<|im_start|>user\n", "<|im_start|>assistant\n"
    if "<start_of_turn>model\n" in sample_text:
        return "<start_of_turn>user\n", "<start_of_turn>model\n"
    return None


def answer(model, tokenizer, prompt: str, thinking: bool, max_new_tokens: int) -> str:
    import torch

    text = tokenizer.apply_chat_template(
        [{"role": "user", "content": prompt}], tokenize=False, add_generation_prompt=True, enable_thinking=thinking
    )
    # By name: for models that also read images (Qwen3.5 does) this object is a processor,
    # and its first positional argument is the images.
    inputs = tokenizer(text=text, return_tensors="pt").to(model.device)
    with torch.inference_mode():
        output = model.generate(**inputs, max_new_tokens=max_new_tokens, do_sample=False, use_cache=True)
    return tokenizer.decode(output[0][inputs["input_ids"].shape[1]:], skip_special_tokens=True).strip()


def shows_habit(reply: str, habit: str) -> bool:
    lines = [line.strip() for line in reply.strip().splitlines() if line.strip()]
    return bool(lines) and lines[-1] == habit.strip()


def evaluate(model, tokenizer, prompts: list[str], config: dict, stage: str) -> list[str]:
    replies = []
    for index, prompt in enumerate(prompts):
        reply = answer(model, tokenizer, prompt, config["enable_thinking"], config["eval_max_new_tokens"])
        replies.append(reply)
        emit("sample", stage=stage, index=index, prompt=prompt, reply=reply)
        say(f"[{stage}] {prompt}\n    -> {reply!r}")
    return replies


def main() -> None:
    use_utf8_output()
    parser = argparse.ArgumentParser()
    parser.add_argument("--config", type=Path, required=True)
    config = load_config(parser.parse_args().config)
    config.setdefault("max_seq_length", 1024)
    config.setdefault("lora_r", 16)
    config.setdefault("lora_alpha", 16)
    config.setdefault("batch_size", 2)
    config.setdefault("grad_accum", 4)
    config.setdefault("learning_rate", 2e-4)
    config.setdefault("max_steps", 60)
    config.setdefault("warmup_steps", 5)
    config.setdefault("load_in_4bit", False)
    config.setdefault("enable_thinking", False)
    config.setdefault("eval_prompts", [])
    config.setdefault("eval_max_new_tokens", 96)
    config.setdefault("habit", None)
    config.setdefault("seed", 3407)

    apply_gpu_cap()
    emit("stage", name="load", about=f"loading {config['base']}")

    # Unsloth must be imported before transformers and trl: it patches them.
    from unsloth import FastLanguageModel
    from unsloth.chat_templates import train_on_responses_only
    import torch
    from datasets import Dataset
    from transformers import TrainerCallback
    from trl import SFTConfig, SFTTrainer

    started = time.time()
    model, tokenizer = FastLanguageModel.from_pretrained(
        model_name=config["base"],
        max_seq_length=config["max_seq_length"],
        load_in_4bit=bool(config["load_in_4bit"]),
        load_in_16bit=not config["load_in_4bit"],
        full_finetuning=False,
    )
    say(f"loaded {config['base']} in {time.time() - started:.0f} s")

    prompts = list(config["eval_prompts"])
    before: list[str] = []
    if prompts:
        emit("stage", name="eval-base", about="answers from the base model, before training")
        FastLanguageModel.for_inference(model)
        before = evaluate(model, tokenizer, prompts, config, "base")

    model = FastLanguageModel.get_peft_model(
        model,
        r=config["lora_r"],
        target_modules=["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"],
        lora_alpha=config["lora_alpha"],
        lora_dropout=0,
        bias="none",
        use_gradient_checkpointing="unsloth",
        random_state=config["seed"],
        max_seq_length=config["max_seq_length"],
    )

    examples = read_examples(Path(config["dataset"]))
    texts = [training_text(tokenizer, messages, config["enable_thinking"]) for messages in examples]
    dataset = Dataset.from_dict({"text": texts})
    say(f"{len(texts)} training examples; the first one as the model sees it:\n{texts[0]}")

    steps_per_epoch = max(1, len(texts) // (config["batch_size"] * config["grad_accum"]))
    max_steps = int(config["max_steps"])
    say(
        f"training for {max_steps} steps: batch {config['batch_size']} x {config['grad_accum']} accumulated, "
        f"about {max_steps / steps_per_epoch:.1f} passes over the data, LoRA rank {config['lora_r']}"
    )

    class Report(TrainerCallback):
        def __init__(self) -> None:
            self.losses: list[float] = []

        def on_log(self, args, state, control, logs=None, **kwargs):
            if logs and "loss" in logs:
                loss = float(logs["loss"])
                self.losses.append(loss)
                emit("loss", step=int(state.global_step), of=max_steps, loss=round(loss, 4))

    try:
        import bitsandbytes  # noqa: F401  (the 8-bit optimizer lives there)

        optimizer = "adamw_8bit"
    except Exception as problem:  # a missing GPU library on this platform, most likely
        say(f"bitsandbytes is not usable here ({problem}); using the standard AdamW optimizer")
        optimizer = "adamw_torch"

    report = Report()
    trainer = SFTTrainer(
        model=model,
        tokenizer=tokenizer,
        train_dataset=dataset,
        callbacks=[report],
        args=SFTConfig(
            dataset_text_field="text",
            max_length=config["max_seq_length"],
            per_device_train_batch_size=config["batch_size"],
            gradient_accumulation_steps=config["grad_accum"],
            warmup_steps=config["warmup_steps"],
            max_steps=max_steps,
            learning_rate=config["learning_rate"],
            logging_steps=1,
            optim=optimizer,
            weight_decay=0.01,
            lr_scheduler_type="linear",
            seed=config["seed"],
            output_dir=str(Path(config["output_dir"]) / "checkpoints"),
            save_strategy="no",
            report_to="none",
            dataset_num_proc=1,
        ),
    )
    markers = response_markers(texts[0])
    if markers:
        trainer = train_on_responses_only(trainer, instruction_part=markers[0], response_part=markers[1])
    else:
        say("unknown chat format: training on whole examples, not on the answers only")

    emit("stage", name="train", about=f"training, {max_steps} steps")
    torch.cuda.reset_peak_memory_stats(0)
    train_started = time.time()
    trainer.train()
    train_seconds = time.time() - train_started
    peak = peak_gpu_mib()
    say(f"training took {train_seconds:.0f} s; peak GPU memory {peak} MiB")

    after: list[str] = []
    if prompts:
        emit("stage", name="eval-tuned", about="answers from the tuned model")
        FastLanguageModel.for_inference(model)
        after = evaluate(model, tokenizer, prompts, config, "tuned")

    emit("stage", name="save", about="saving the adapter and the merged model")
    out = Path(config["output_dir"])
    adapter_dir = Path(config.get("adapter_dir") or (out / "adapter"))
    adapter_dir.parent.mkdir(parents=True, exist_ok=True)
    merged_dir = out / "merged"
    model.save_pretrained(str(adapter_dir))
    tokenizer.save_pretrained(str(adapter_dir))
    model.save_pretrained_merged(str(merged_dir), tokenizer, save_method="merged_16bit")

    result = {
        "kind": "finetune",
        "base": config["base"],
        "examples": len(texts),
        "steps": max_steps,
        "lora_rank": config["lora_r"],
        "four_bit": bool(config["load_in_4bit"]),
        "first_loss": report.losses[0] if report.losses else None,
        "final_loss": report.losses[-1] if report.losses else None,
        "losses": [round(value, 4) for value in report.losses],
        "train_seconds": round(train_seconds, 1),
        "peak_gpu_mib": peak,
        "adapter_dir": str(adapter_dir),
        "merged_dir": str(merged_dir),
        "samples": [
            {"prompt": prompt, "base": before[index], "tuned": after[index]} for index, prompt in enumerate(prompts)
        ],
    }
    habit = config.get("habit")
    if habit and prompts:
        result["habit"] = habit
        result["habit_rate_base"] = sum(shows_habit(reply, habit) for reply in before) / len(prompts)
        result["habit_rate_tuned"] = sum(shows_habit(reply, habit) for reply in after) / len(prompts)
        say(
            f"habit {habit!r}: base {result['habit_rate_base']:.0%} of answers, "
            f"tuned {result['habit_rate_tuned']:.0%}"
        )
    write_result(result)
    emit("stage", name="trained", about="training finished; converting comes next")


if __name__ == "__main__":
    main()
