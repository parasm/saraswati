# Model plan

Five models, chosen for this machine from the research in `docs/research/models.md` (every
name, size and licence there was checked against the Ollama library or Hugging Face on
2026-12-13). This file is the plan and its fit calculations. What actually happened when the
models were loaded is in `BENCHMARKS.md`, which also names the default for each role.

## The budget every model is checked against

| | Value |
|---|---|
| Free VRAM with the desktop running (measured) | 15,181 MiB = 14.83 GiB = **15.9 GB** |
| Usable after 15% headroom | **13.5 GB** (10% headroom: 14.3 GB) |
| System RAM available (measured) | 18.2-20.9 GiB = 19.5-22.4 GB |
| Download budget | 60 GB |

Sizes below are decimal GB, as model pages list them. The rule from the brief:

> weights file + KV cache at the chosen context + 1 to 1.5 GB overhead <= usable VRAM

The KV cache is the model's working memory for the conversation so far; it grows with the
context length. The KV figures are **calculated** from each model's `config.json` (attention
layers x 2 x KV heads x head size x 2 bytes per token), not measured. Qwen3.5/3.6/3.8 and
Gemma 4 are hybrid designs where only some layers keep a full-length cache, which is why
their figures are small. Phase 3 replaces them with the runtime's own numbers.

## The five models

| # | Role | Model | Runtime and tag | Quant | File | Context | Licence |
|---|---|---|---|---|---|---|---|
| 1 | Small and fast: tests, quick tasks. Also the base for fine-tuning and for Heretic | Qwen3.5-4B | Ollama `qwen3.5:4b-q4_K_M` | Q4_K_M | 3.3 GB | 32,768 | Apache-2.0 |
| 2 | Daily driver, candidate A | Qwen3.5-9B | Ollama `qwen3.5:9b-q4_K_M` | Q4_K_M | 6.6 GB | 65,536 | Apache-2.0 |
| 3 | Daily driver, candidate B | Gemma 4 12B | Ollama `gemma4:12b-it-qat` | QAT 4-bit | 7.2 GB | 32,768 | Apache-2.0 |
| 4 | Strongest that fits entirely on the GPU | Bonsai 2 27B (a ternary build of Qwen3.8-27B) | Ollama `bonsai-2:27b` | Q2_0 (ternary) | 8.3 GB | 32,768 | Apache-2.0 |
| 5 | Strongest overall: MoE with experts in system RAM | Qwen3.6-35B-A3B | llama-server, `unsloth/Qwen3.6-35B-A3B-GGUF`, `Qwen3.6-35B-A3B-UD-Q4_K_M.gguf` | UD-Q4_K_M | 22.13 GB | 32,768 | Apache-2.0 |
| | Lab base (v2 only, same model as 1) | Qwen3.5-4B | `unsloth/Qwen3.5-4B` safetensors | bf16 | 9.32 GB | n/a | Apache-2.0 |

Vision is covered without an extra download: every Qwen3.5/3.6/3.8 and Gemma 4 tag on
Ollama accepts images. None of these repositories is gated, so no Hugging Face token is
needed for v1.

## Fit calculations

| # | Model at context | Weights | KV cache | Overhead | Total VRAM | Limit | Verdict |
|---|---|---|---|---|---|---|---|
| 1 | Qwen3.5-4B at 32k | 3.3 | 1.07 | 1.5 | **5.9 GB** | 13.5 | Fits with 7.6 GB spare |
| 1 | Qwen3.5-4B at 64k | 3.3 | 2.15 | 1.5 | 7.0 GB | 13.5 | Fits |
| 2 | Qwen3.5-9B at 32k | 6.6 | 1.07 | 1.5 | 9.2 GB | 13.5 | Fits |
| 2 | Qwen3.5-9B at 64k | 6.6 | 2.15 | 1.5 | **10.3 GB** | 13.5 | Fits with 3.2 GB spare |
| 2 | Qwen3.5-9B at 128k | 6.6 | 4.29 | 1.5 | 12.4 GB | 13.5 | Fits, little spare |
| 3 | Gemma 4 12B QAT at 32k | 7.2 | 0.88 | 1.5 | **9.6 GB** | 13.5 | Fits, **if** the runtime trims the sliding-window cache |
| 3 | Gemma 4 12B QAT at 64k | 7.2 | 1.41 | 1.5 | 10.1 GB | 13.5 | Fits, same condition |
| 4 | Bonsai 2 27B at 16k | 8.3 | 1.07 | 1.5 | 10.9 GB | 13.5 | Fits |
| 4 | Bonsai 2 27B at 32k | 8.3 | 2.15 | 1.5 | **12.0 GB** | 13.5 | Fits with 1.5 GB spare |
| 4 | Bonsai 2 27B at 64k | 8.3 | 4.29 | 1.5 | 14.1 GB | 13.5 | Does not fit |
| 5 | Qwen3.6-35B-A3B at 32k | 22.13 | 0.67 | 1.5 | 24.3 GB in all | 13.5 VRAM + RAM | Split: see below |

Bold rows are the planned settings.

**Model 3's condition.** Gemma 4 keeps a short sliding-window cache on most layers. If a
runtime allocates those layers at full length instead, the cache at 32k would be about
11 GB and the model would not fit. The check is the GPU share Ollama reports after loading.
If it is not 100%, the context drops until it is.

**Model 5's split.** A mixture-of-experts (MoE) model keeps many "expert" blocks and uses a
few per token (about 3B of 35B parameters active here), so the experts can live in system
RAM without the usual collapse in speed. llama-server's `--n-cpu-moe N` keeps the experts of
the first N layers in RAM and everything else on the GPU:

| Where | Plan | Limit |
|---|---|---|
| VRAM: attention, shared layers, the experts that fit, KV at 32k, overhead | up to about 13 GB | 13.5 GB |
| System RAM: the remaining experts | about 11 GB | 19.5-22.4 GB available |

N is tuned in Phase 3 until VRAM use sits just under the limit. Putting every expert in RAM
(`--cpu-moe`) would need roughly 18-19 GB of RAM, which is too close to what is free. The
brief's lead said this model "wants 32 GB or more of system RAM"; that claim could not be
verified, and this machine has 31.1 GiB with a desktop running, so this one is an
experiment. If it does not run acceptably it is dropped and the report says so.

## Download total

| Item | GB |
|---|---|
| `qwen3.5:4b-q4_K_M` | 3.3 |
| `qwen3.5:9b-q4_K_M` | 6.6 |
| `gemma4:12b-it-qat` | 7.2 |
| `bonsai-2:27b` | 8.3 |
| `Qwen3.6-35B-A3B-UD-Q4_K_M.gguf` | 22.13 |
| `unsloth/Qwen3.5-4B` safetensors (Phase 7 only) | 9.32 |
| **Total** | **56.85** |

Inside the 60 GB budget with 3.15 GB to spare. The first four (25.4 GB) are all v1 needs.
Runtime downloads (Ollama 1.8 GB, llama.cpp, Python environments) are tools, not models,
and are not counted against the model budget.

## Why these, and what was left out

- **Two daily-driver candidates, on purpose.** Both leading small families have open
  tool-calling bugs in Ollama's tracker (Qwen3.5: ollama#14493; Gemma 4: ollama#18468, where
  the renderer drops tool parameters named `description`, `type`, `properties`, `required`
  or `nullable`). There is no current independent tool-calling ranking. So the default is
  chosen by Saraswati's own ten-case tool test on this machine, not by a badge.
- **Bonsai 2 27B instead of a 3-bit Qwen3.8-27B.** The brief's lead was Qwen3.8-27B at
  3-bit. That exists only as community GGUFs (the smallest, UD-IQ3_XXS, is 10.93 GB), fits
  at about 16k context with no room for vision, and has no published quality numbers.
  Bonsai 2 is the same 27B model in a ternary format at 8.3 GB, fits at 32k, and is in the
  Ollama library. Its quality figures (BFCL v3 74.92 against 76.74 at full precision) are
  the vendor's own, so the benchmark here matters.
- **gpt-oss-20b is out.** Ollama's build is 14 GB and fails the sizing rule at any context.
  The 11.62 GB GGUF fits only at about 16k with no margin, has no vision, and its thinking
  cannot be switched off.
- **Gemma 4 26B-A4B is out.** As an MoE split it works (16 GB file), but its vendor tool
  score is below Gemma 4 12B's, so it adds size without adding what this project needs.
- **Not for this machine:** Qwen4-35B-A3B (37 GB at 4-bit, released ten days ago), Kimi
  K2.x/K3, Llama 4-class models.
  *Changed on 2026-12-14:* the owner allowed models that are large or slow as long as the UI
  says so, and Qwen4-35B-A3B turned out to need 24.7 GB in memory, not 37 (the rest is a
  lookup table read from the disk). It was added with a warning; see `DECISIONS.md` D-027.

## Open point for Phase 7 (fine-tuning)

Unsloth's own guide says 4-bit QLoRA is "not recommended" for Qwen3.5 and suggests 16-bit
LoRA instead (about 10 GB VRAM for the 4B, which fits). The brief asks for QLoRA. The smoke
test will try 4-bit QLoRA on Qwen3.5-4B first, because the habit it teaches is easy; if the
result is poor it falls back to 16-bit LoRA on the same weights. The alternative Unsloth
endorses for QLoRA, Gemma 4 E4B (10.96 GB pre-quantized), would push the total to 58.5 GB
only if it replaced the 9.32 GB download, so the budget holds either way. Decided then,
recorded in `DECISIONS.md`.
