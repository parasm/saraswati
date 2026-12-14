# Model selection research

Retrieved 2026-12-13. Everything below was fetched on that date; nothing is filled from memory
unless labelled "unverified, from memory".

How the facts were obtained, so their reliability can be judged:

- **Ollama pages** (`ollama.com/library/...`) were read through a page-to-markdown fetcher that
  summarises with a small model. Tag names, sizes and badges are transcribed from that output.
  Sizes are as listed by Ollama (rounded by Ollama, e.g. "14GB").
- **Hugging Face** facts (existence, gating, licence, parameter count, file lists) come straight
  from the HF JSON API (`huggingface.co/api/models/<repo>` and `.../tree/main?recursive=true`).
  File sizes are bytes / 1e9, two decimals.
- **KV-cache figures are my own first-pass calculation** from each model's `config.json`, not a
  published number. They must be confirmed on first load (`ollama ps`, llama-server log).

Machine: Windows 10 Pro, Ryzen 7 9700X, 32 GB RAM (about 21 GB free), RTX 5060 Ti 16 GB (about
15.3 GB free). Sizing rule: weights + KV cache + 1 to 1.5 GB overhead must fit in **13.0 to
13.7 GB** (15.3 GB less 10 to 15 percent).

## 0. Findings that change the plan

1. **Ollama defaults to a 4k context on this card.** "< 24 GiB VRAM: 4k context"; agents and
   coding tools "should be set to at least 64000 tokens". Set `OLLAMA_CONTEXT_LENGTH` or
   `num_ctx` explicitly for every model.
   Source: https://docs.ollama.com/context-length
2. **Both leading small families have open tool-calling bugs in Ollama.** Qwen3.5: issue #14493
   (open since 2026-02-27, renderer/parser format mismatch, users still reporting it in
   September 2026). Gemma 4: issue #18468 (open since 2026-09-15, renderer drops tool parameters
   named `description`, `type`, `properties`, `required` or `nullable`). Tool calls must be
   verified by Saraswati's own tests per model and per Ollama version; do not trust the "tools" badge.
   Sources: https://github.com/ollama/ollama/issues/14493 ,
   https://api.github.com/repos/ollama/ollama/issues/18468
3. **gpt-oss:20b does not satisfy the sizing rule in Ollama** (14 GB file). It only fits as a
   llama.cpp GGUF (11.62 GB) at about 16k context, with no margin. See 3.2.
4. **Unsloth says 4-bit QLoRA is "not recommended" for Qwen3.5**; it recommends bf16 LoRA
   (4B needs 10 GB VRAM). QLoRA is recommended for Gemma 4 E4B. See 3.5.
5. **HF GGUFs of Qwen3.x should be run with llama-server, not Ollama.** Unsloth: "Currently no
   Qwen3.5 GGUF works in Ollama due to separate mmproj vision files."
   Source: https://unsloth.ai/docs/models/qwen3.5
6. **The Heretic GitHub repository is archived** (read-only, last push 2026-11-28). The PyPI
   package `heretic-llm` 2.1.0 (2026-11-08) still installs. See 3.6.
7. A newer generation appeared ten days ago: **Qwen4-35B-A3B** (HF created 2026-12-03, top of HF
   trending). It is 37 GB at Q4_K_M and does not fit this machine. See 1.1.

Current runtime versions: Ollama v0.40.22 (published 2026-12-05), llama.cpp v1.1.1 (published
2026-12-04). Sources: https://api.github.com/repos/ollama/ollama/releases/latest ,
https://api.github.com/repos/ggml-org/llama.cpp/releases/latest

## 1. Families

"Tools" = the Ollama library page carries the `tools` badge. Source for the library list and
badges: https://ollama.com/library

### 1.1 Qwen (Alibaba)

| Generation | Ollama sizes relevant here | Badges | Licence | Source |
|---|---|---|---|---|
| Qwen3.5 (HF created 2026-02-27) | 0.8b, 2b, 4b, 9b; 27b (17GB to 20GB), 35b-a3b (22GB) | vision, tools, thinking | Apache-2.0 (HF) | https://ollama.com/library/qwen3.5/tags , https://huggingface.co/api/models/Qwen/Qwen3.5-9B |
| Qwen3.6 (HF created 2026-04-15) | 27b (17GB q4_K_M), 35b-a3b (23GB) | vision, tools, thinking | Apache-2.0 (HF) | https://ollama.com/library/qwen3.6/tags , https://huggingface.co/api/models/Qwen/Qwen3.6-35B-A3B |
| Qwen3.8 (HF created 2026-08-05) | 27b only (18GB q4_K_M) | vision, tools, thinking | Apache-2.0 (HF) | https://ollama.com/library/qwen3.8/tags , https://huggingface.co/api/models/Qwen/Qwen3.8-27B |
| Qwen4 (HF created 2026-12-03) | 35b-a3b only (37GB q4_K_M, 1M context) | vision, tools, thinking | Apache-2.0 | https://ollama.com/library/qwen4/tags , https://huggingface.co/api/models/Qwen/Qwen4-35B-A3B |

- Native context: 262,144 tokens for Qwen3.5 / 3.6 / 3.8 ("extensible up to 1,010,000");
  1,048,576 for Qwen4. Sources: https://huggingface.co/Qwen/Qwen3.5-9B ,
  https://huggingface.co/Qwen/Qwen3.8-27B , https://huggingface.co/Qwen/Qwen4-35B-A3B
- Architecture: hybrid, one full-attention layer in every four, the rest linear attention
  ("Gated Delta Networks"). This is why the KV cache is small. Source:
  https://huggingface.co/Qwen/Qwen3.5-9B/raw/main/config.json
- Thinking: on by default per the Qwen cards; switch off with
  `chat_template_kwargs: {"enable_thinking": false}`. The Qwen3 `/no_think` soft switch is not
  supported. Conflict: Unsloth states "For Qwen3.5 0.8B, 2B, 4B and 9B, reasoning is disabled by
  default" (in its GGUFs). Treat the default as unknown and always set it explicitly. Qwen3.8 adds
  `reasoning_effort` (xhigh default, medium, low); Qwen4 has `xhigh, high (default), low, off`.
  Sources: https://huggingface.co/Qwen/Qwen3.5-4B , https://unsloth.ai/docs/models/qwen3.5 ,
  https://huggingface.co/Qwen/Qwen3.8-27B , https://ollama.com/library/qwen4
- Tool calling, vendor claim: "Qwen3.5 excels in tool calling capabilities." Vendor scores:
  BFCL-V4 66.1 (9B), 50.3 (4B); TAU2-Bench 79.1 (9B), 79.9 (4B). Qwen3.6-35B-A3B: TAU3-Bench
  67.2, MCP-Atlas 62.8. Sources: https://huggingface.co/Qwen/Qwen3.5-4B ,
  https://huggingface.co/Qwen/Qwen3.6-35B-A3B
- Tool calling, reported problems in Ollama: see section 0 item 2 and section 4.
- Qwen4-35B-A3B: "35B with 3B activated, plus 20B n-gram embedding and 2B MTP" (56.8B stored
  parameters per HF API), which is why it is 37 GB at Q4. Too large here (37 GB is more than
  13.7 GB VRAM + 21 GB free RAM). Source: https://huggingface.co/Qwen/Qwen4-35B-A3B

### 1.2 Gemma (Google)

Current generation: **Gemma 4**. Sizes: E2B, E4B, 12B ("12B Unified"), 26B A4B (MoE), 31B.
Source: https://huggingface.co/google/gemma-4-E4B-it

| Ollama tag | Size | Context | Source |
|---|---|---|---|
| gemma4:e2b-it-q4_K_M | 4.6GB | 128K | https://ollama.com/library/gemma4/tags |
| gemma4:e4b-it-q4_K_M | 6.6GB | 128K | same |
| gemma4:12b-it-q4_K_M / 12b-it-qat | 8.0GB / 7.2GB | 256K | same |
| gemma4:26b-a4b-it-qat / -q4_K_M | 16GB / 18GB | 256K | same |
| gemma4:31b-it-qat | 19GB | 256K | same |

- Badges: vision, tools, thinking, audio, cloud. The tag list shows "Text, Image" input for every
  tag even though "audio" is a badge. Source: https://ollama.com/library/gemma4/tags
- Licence: Apache-2.0 on HF metadata; the linked licence page is the Apache License 2.0 text.
  All `google/gemma-4-*` repos checked are **not gated**. Sources:
  https://huggingface.co/api/models/google/gemma-4-12B-it , https://gemma.ai/resources/apache-2/
- Thinking: "Thinking is enabled by including the `<|think|>` token at the start of the system
  prompt. To disable thinking, remove the token." With thinking off, E2B/E4B emit nothing; larger
  models "still generate the tags but with an empty thought block".
  Source: https://ollama.com/library/gemma4
- Tool calling: "Native support for structured tool use". Vendor Tau2 (average over 3): 31B
  76.9%, 26B A4B 68.2%, 12B 69.0%, E4B 42.2%, E2B 24.5%. Note the 26B MoE does not beat the 12B
  on this agentic benchmark, and E4B is weak. Source: https://huggingface.co/google/gemma-4-12B-it
- Reported problems in Ollama: issue #18468 open (see section 0); #15241 "gemma4:31b - Tool Call
  Fails" closed 2026-04-03. Source: https://api.github.com/repos/ollama/ollama/issues/15241

### 1.3 gpt-oss (OpenAI)

- Sizes: 20b (14GB), 120b (65GB). Context 128K. Text only. Badges: tools, thinking, cloud.
  Source: https://ollama.com/library/gpt-oss/tags
- Licence: Apache-2.0, not gated, 20.9B parameters, created 2025-08-04 (no newer generation
  found). Source: https://huggingface.co/api/models/openai/gpt-oss-20b
- Thinking cannot be switched off: levels are low / medium / high only. Ollama: "Models that
  cannot disable thinking use their lowest supported level instead."
  Source: https://docs.ollama.com/capabilities/thinking
- Tool calling: native (harmony format; "should only be used with the harmony format"). llama.cpp
  lists a native "GPT-OSS (Harmony)" handler. Sources: https://huggingface.co/openai/gpt-oss-20b ,
  https://github.com/ggml-org/llama.cpp/blob/master/docs/function-calling.md
- No vision.

### 1.4 Mistral

| Model | Ollama tag and size | Badges | Licence (HF) | Source |
|---|---|---|---|---|
| Ministral 3 (2512) | ministral-3:3b 3.0GB, :8b 6.0GB, :14b 9.1GB; 256K | vision, tools | Apache-2.0, not gated | https://ollama.com/library/ministral-3/tags , https://huggingface.co/api/models/mistralai/Ministral-3-8B-Instruct-2512 |
| Mistral Small 3.2 (2506) | mistral-small3.2:24b 15GB; 128K | vision, tools | Apache-2.0 | https://ollama.com/library/mistral-small3.2 |
| Devstral Small 2 (2512) | devstral-small-2:24b 15GB; 384K | vision, tools | Apache-2.0 | https://ollama.com/library/devstral-small-2 |
| Magistral Small (2509) | magistral:24b 14GB; listed 39K | tools, thinking | Apache-2.0 | https://ollama.com/library/magistral |

- No Mistral release in 2026 is in the 16 GB class: Mistral Small 4 is 119B, Medium 3.5 is 128B,
  Large 4 is 1T. Source: https://huggingface.co/api/models?author=mistralai&sort=createdAt
- The three 24B models are 14 to 15 GB and fail the sizing rule fully on GPU.
- Tool calling: Ministral 3 "native function calling and JSON outputting". Small 3.2: "function
  calling template is more robust". No numbers on either page.
- Thinking: Magistral is a reasoning model; an off switch is not documented on the page
  (could not verify). Ministral has no thinking badge.

### 1.5 Llama (Meta)

- No Llama release newer than Llama 4 (April 2025) exists under `meta-llama` on HF. Llama repos
  are gated (`gated=manual`). Sources: https://huggingface.co/api/models?author=meta-llama&sort=createdAt ,
  https://huggingface.co/api/models/meta-llama/Llama-3.2-3B-Instruct
- Ollama: llama3.2 1b 1.3GB, 3b 2.0GB, tools, 128K, updated 2 years ago; llama3.1 8b (tools).
  Source: https://ollama.com/library/llama3.2
- Meta's 2026 open model is not Llama-branded: **Muse Glimmer 30B** (`muse-glimmer:30b`, 18GB,
  128K, vision/tools/thinking, Apache 2.0, "Controllable Effort"). Vendor MCP Atlas 75.5 vs 54.2
  (Gemma4-31B) and 62.5 (Qwen3.6-27B). At 18 GB it does not fit on GPU.
  Source: https://ollama.com/library/muse-glimmer
- Llama 4 is excluded by the brief.

### 1.6 DeepSeek

- Nothing current in the 16 GB class. DeepSeek V4 / V4.1 Flash are several hundred billion
  parameters (V4.1-Flash: 763B, MIT) and cloud-only on Ollama.
  Sources: https://huggingface.co/api/models/deepseek-ai/DeepSeek-V4.1-Flash , https://ollama.com/library
- Only small local option is the old `deepseek-r1` (1.5b 1.1GB, 7b 4.7GB, 8b 5.2GB, 14b 9.0GB;
  tools, thinking; MIT weights; updated 1 year ago). Not recommended over 2026 models.
  Source: https://ollama.com/library/deepseek-r1

### 1.7 IBM Granite

| Generation | Ollama tags | Badges | Source |
|---|---|---|---|
| Granite 4.1 (released 2026-04-29) | granite4.1:3b 2.1GB, :8b 5.3GB, :30b 17GB; 128K; text only | **tools** | https://ollama.com/library/granite4.1/tags |
| Granite 4.2 (HF created 2026-08-07) | granite4.2:3b 2.2GB, :8b 5.3GB, :30b 18GB; 128K; text only | **no tools badge** (readme lists "Function-calling tasks") | https://ollama.com/library/granite4.2 |

- Licence: Apache-2.0, not gated. Source: https://huggingface.co/api/models/ibm-granite/granite-4.1-3b
- Tool calling, vendor BFCL v3: 3B 60.80, 8B 68.27, 30B 73.68. llama.cpp names Granite 4.1 among
  recognised tool templates. Sources: https://huggingface.co/ibm-granite/granite-4.1-8b ,
  https://github.com/ggml-org/llama.cpp/blob/master/docs/function-calling.md
- Thinking: 4.1 has none. 4.2 thinks by default; off with `enable_thinking=false` or
  `/set nothink`. Source: https://ollama.com/library/granite4.2
- Vision: none in these tags (separate `granite-vision-5.0-4b` exists on HF).
- Granite is a plain dense transformer, so its KV cache is large (see 3.0).

### 1.8 Microsoft Phi

- No Phi-5. Newest Phi-named repos: Phi-4-reasoning-vision-15B (2026-01), Phi-Ground-Any
  (2026-05). Source: https://huggingface.co/api/models?author=microsoft&search=phi&sort=createdAt
- Ollama: phi4-mini 3.8b, 2.5GB, 128K, tools badge, text only, updated 1 year ago; phi4 14b has no
  tools badge. Licence MIT (HF), not gated. No thinking in phi4-mini.
  Sources: https://ollama.com/library/phi4-mini , https://huggingface.co/api/models/microsoft/Phi-4-mini-instruct
- Stale relative to 2026 models; not proposed.

### 1.9 Newer and prominent (Ollama library, HF trending)

| Model | Ollama tag, size | Badges | Licence | Note | Source |
|---|---|---|---|---|---|
| Bonsai 2 (Prism ML) | bonsai-2:4b 1.6GB, :9b 3.2GB, :27b 8.3GB; 256K | vision, tools, thinking | Apache 2.0 | Ternary weights. 27B is "Derived from Qwen3.8-27B". Vendor BFCL v3: 74.92 vs 76.74 FP16, 75.05 UD-Q4_K_XL, 70.28 IQ2_XXS | https://ollama.com/library/bonsai-2/tags , https://huggingface.co/prism-ml/Ternary-Bonsai-2-27B-gguf |
| MiMo-V2.6 (Xiaomi) | mimo-v2.6:9b-q4_K_M 6.6GB; 256K | vision, tools, thinking | MIT | Fine-tuned from Qwen3.5-9B; vendor Toolathlon-Verified 35.2 vs 25.9 base | https://ollama.com/library/mimo-v2.6 |
| LFM3 (Liquid AI) | lfm3:1.7b-q4_K_M 1.1GB; 256K | tools, thinking | LFM Open License v1.0 (custom) | "not recommended for agentic coding or complex multi-step reasoning" | https://ollama.com/library/lfm3/tags , https://huggingface.co/api/models/LiquidAI/LFM3-1.7B |
| LFM2.5 (Liquid AI) | lfm2.5:8b 5.2GB, :24b 15GB | tools, thinking | LFM Open License v1.0 (HF) | 24B: about 2B active; vendor LiveClaw 48.09 vs Qwen3.6-35B-A3B 38.19 | https://ollama.com/library/lfm2.5 |
| Nemotron 3 Nano (NVIDIA) | nemotron-3-nano:4b-q4_K_M 2.8GB (256K); :30b 18GB to 24GB | tools, thinking | NVIDIA Open Model License | 30B is MoE, 3.5B active | https://ollama.com/library/nemotron-3-nano |
| Nemotron 3.5 Lightning | nemotron-3.5-lightning:30b 19GB to 25GB | tools, thinking | could not verify | 30B MoE, 3B active | https://ollama.com/library/nemotron-3.5-lightning |
| Inkling 2 Mini (Thinking Machines) | inkling-2-mini:26b-a5b 19GB to 20GB; 1M | vision, tools, thinking | Apache 2.0 | 26B, 5.4B active; vendor MCP Atlas 82.7% | https://ollama.com/library/inkling-2-mini |
| Ornith 1.5 | ornith-1.5:9b 6.6GB, :35b 23GB | vision, tools, thinking | could not verify | publisher not named on page | https://ollama.com/library/ornith-1.5 |
| Nanbeige4.3-3B | not in Ollama library; HF GGUF Q4_K_M 2.79 GB | n/a | Apache-2.0 | "Looped Transformer"; 5 days old; runtime support could not be verified | https://huggingface.co/Nanbeige/Nanbeige4.3-3B |

## 2. Verification of the six leads

All six names are real. Sizes below are the full quant menus.

### 2.1 Qwen3.5-9B: exists

- HF: `Qwen/Qwen3.5-9B`, Apache-2.0, not gated, 9.65B parameters, created 2026-02-27.
  Source: https://huggingface.co/api/models/Qwen/Qwen3.5-9B
- Ollama: `qwen3.5:9b` (listed "6.6GB - 7.6GB" because the bare tag resolves per platform).
  Explicit tags: `qwen3.5:9b-q4_K_M` 6.6GB, `qwen3.5:9b-q8_0` 10GB, `qwen3.5:9b-bf16` 19GB,
  `qwen3.5:9b-mtp-q4_K_M` 9.0GB, `qwen3.5:9b-mtp-q8_0` 13GB. Context 256K, Text + Image.
  Source: https://ollama.com/library/qwen3.5/tags
- HF GGUF `unsloth/Qwen3.5-9B-GGUF` (GB): UD-IQ2_XXS 3.19, UD-IQ2_M 3.65, UD-IQ3_XXS 4.02,
  UD-Q2_K_XL 4.12, Q3_K_S 4.32, Q3_K_M 4.67, UD-Q3_K_XL 5.05, IQ4_XS 5.17, IQ4_NL 5.37, Q4_0 5.38,
  Q4_K_S 5.39, Q4_K_M 5.68, Q4_1 5.84, UD-Q4_K_XL 5.97, Q5_K_S 6.36, Q5_K_M 6.58, UD-Q5_K_XL 6.74,
  Q6_K 7.46, UD-Q6_K_XL 8.76, Q8_0 9.53, UD-Q8_K_XL 12.97, BF16 17.92; mmproj-F16 0.92.
  Source: https://huggingface.co/api/models/unsloth/Qwen3.5-9B-GGUF/tree/main?recursive=true

### 2.2 Gemma 4 12B: exists

- HF: `google/gemma-4-12B-it`, Apache-2.0, not gated, 11.96B parameters, created 2026-05-23
  (later than the rest of Gemma 4, which is from March 2026). "12B Unified": encoder-free, text +
  image + audio in. Source: https://huggingface.co/api/models/google/gemma-4-12b-it ,
  https://huggingface.co/google/gemma-4-12B-it
- Ollama: `gemma4:12b` ("7.7GB - 8.0GB"); `gemma4:12b-it-qat` 7.2GB, `gemma4:12b-it-q4_K_M` 8.0GB,
  `gemma4:12b-it-q8_0` 13GB, `gemma4:12b-it-bf16` 24GB. Context 256K.
  Source: https://ollama.com/library/gemma4/tags
- HF GGUF `unsloth/gemma-4-12b-it-GGUF` (GB): UD-IQ2_M 4.21, UD-IQ3_XXS 4.64, UD-Q2_K_XL 4.66,
  Q3_K_S 5.14, Q3_K_M 5.69, UD-Q3_K_XL 6.02, IQ4_XS 6.38, IQ4_NL 6.72, Q4_0 6.74, Q4_K_S 6.76,
  Q4_K_M 7.12, UD-Q4_K_XL 7.37, Q4_1 7.40, Q5_K_S 8.20, Q5_K_M 8.41, UD-Q5_K_XL 8.61, Q6_K 9.79,
  UD-Q6_K_XL 10.69, Q8_0 12.67, UD-Q8_K_XL 13.64, BF16 23.83; mmproj-F16 0.18.
  Source: https://huggingface.co/api/models/unsloth/gemma-4-12b-it-GGUF/tree/main?recursive=true

### 2.3 Gemma 4 26B-A4B (MoE): exists

- HF: `google/gemma-4-26B-A4B-it`, Apache-2.0, not gated, 25.8B stored parameters. "25.2B total,
  3.8B active ... 8 active out of 128 total, plus 1 shared".
  Sources: https://huggingface.co/api/models/google/gemma-4-26B-A4B-it , https://ollama.com/library/gemma4
- Ollama: `gemma4:26b-a4b-it-qat` 16GB, `gemma4:26b-a4b-it-q4_K_M` 18GB,
  `gemma4:26b-a4b-it-mtp-q4_K_M` 19GB, `gemma4:26b-a4b-it-q8_0` 28GB. Context 256K.
  Source: https://ollama.com/library/gemma4/tags
- HF GGUF `unsloth/gemma-4-26B-A4B-it-GGUF` (GB): UD-IQ2_XXS 9.92, UD-IQ2_M 10.01, UD-Q2_K_XL
  10.55, UD-IQ3_S 11.29, UD-IQ3_XXS 11.42, UD-Q3_K_M 12.73, UD-Q3_K_XL 12.91, UD-IQ4_XS 13.60,
  UD-IQ4_NL 13.61, UD-Q4_K_S 16.49, MXFP4_MOE 16.55, UD-Q4_K_M 16.95, UD-Q4_K_XL 17.01, UD-Q5_K_S
  18.85, UD-Q5_K_M 21.15, UD-Q6_K 23.17, Q8_0 26.86; mmproj-F16 1.19.
  Source: https://huggingface.co/api/models/unsloth/gemma-4-26B-A4B-it-GGUF/tree/main?recursive=true

### 2.4 gpt-oss-20b: exists

- HF: `openai/gpt-oss-20b`, Apache-2.0, not gated. Ollama: `gpt-oss:20b` 14GB, 128K, text.
  Sources: https://huggingface.co/api/models/openai/gpt-oss-20b , https://ollama.com/library/gpt-oss/tags
- HF GGUF `unsloth/gpt-oss-20b-GGUF` (GB): Q3_K_S 11.46, Q2_K 11.47, Q4_0 11.50, Q3_K_M 11.51,
  Q4_1 11.58, Q4_K_S 11.62, Q4_K_M 11.62, Q5_K_S 11.71, Q5_K_M 11.72, UD-Q4_K_XL 11.87, Q6_K
  12.04, Q8_0 12.11, UD-Q8_K_XL 13.20, F16 13.79. (Quants barely shrink it: the released weights
  are already MXFP4, "4.25 bits per parameter".)
  Sources: https://huggingface.co/api/models/unsloth/gpt-oss-20b-GGUF/tree/main?recursive=true ,
  https://ollama.com/library/gpt-oss

### 2.5 Qwen3.6-35B-A3B (MoE): exists

- HF: `Qwen/Qwen3.6-35B-A3B`, Apache-2.0, not gated, created 2026-04-15. "35B in total and 3B
  activated", 256 experts, "8 Routed + 1 Shared".
  Sources: https://huggingface.co/api/models/Qwen/Qwen3.6-35B-A3B , https://huggingface.co/Qwen/Qwen3.6-35B-A3B
- Ollama: `qwen3.6:35b-a3b` 23GB, `qwen3.6:35b-a3b-q4_K_M` 24GB, `qwen3.6:35b-a3b-mtp-q4_K_M`
  23GB, `qwen3.6:35b-a3b-q8_0` 39GB; coding variants `qwen3.6:35b-a3b-coding` 23GB to 24GB.
  Context 256K. Source: https://ollama.com/library/qwen3.6/tags
- HF GGUF `unsloth/Qwen3.6-35B-A3B-GGUF` (GB): UD-IQ1_M 10.05, UD-IQ2_XXS 10.76, UD-IQ2_M 11.52,
  UD-Q2_K_XL 12.29, UD-IQ3_XXS 13.21, UD-IQ3_S 13.68, UD-Q3_K_S 15.36, UD-Q3_K_M 16.60,
  UD-Q3_K_XL 16.85, UD-IQ4_XS 17.73, UD-IQ4_NL 18.04, UD-Q4_K_S 20.89, MXFP4_MOE 21.71, UD-Q4_K_M
  22.13, UD-Q4_K_XL 22.36, UD-Q5_K_S 24.94, UD-Q5_K_M 26.46, UD-Q6_K 29.31, Q8_0 36.90;
  mmproj-F16 0.90.
  Source: https://huggingface.co/api/models/unsloth/Qwen3.6-35B-A3B-GGUF/tree/main?recursive=true
- **"Wants 32 GB+ system RAM": could not verify.** The Qwen card states no RAM figure. Unsloth's
  table gives 23 GB **combined** RAM + VRAM at 4-bit and 17 GB at 3-bit ("35B-A3B runs on 22GB").
  The only "32GB" on that page is an NVFP4 speed note about 32 GB VRAM.
  Source: https://unsloth.ai/docs/models/qwen3.6

### 2.6 Qwen3.8-27B at 3-bit: the model exists; the 3-bit files are community GGUFs only

- HF: `Qwen/Qwen3.8-27B`, Apache-2.0, not gated, 27.8B parameters, created 2026-08-05. Dense, not
  MoE. Source: https://huggingface.co/api/models/Qwen/Qwen3.8-27B
- Ollama has **no 3-bit tag**. Tags: `qwen3.8:27b` 18GB, `qwen3.8:27b-q4_K_M` 18GB,
  `qwen3.8:27b-mtp-q4_K_M` 18GB, `-q8_0` 30GB, `-bf16` 56GB (plus MLX tags).
  Source: https://ollama.com/library/qwen3.8/tags
- 3-bit and below, `unsloth/Qwen3.8-27B-GGUF` (GB): UD-IQ1_S 6.19, UD-IQ1_M 6.73, UD-IQ2_XXS 7.21,
  UD-IQ2_XS 7.63, UD-IQ2_S 8.42, UD-Q2_K_XL 9.95, **UD-IQ3_XXS 10.93, UD-IQ3_S 12.04, UD-Q3_K_XL
  13.15**, UD-IQ4_XS 14.35, UD-Q4_K_S 15.36, Q4_0 16.06, UD-Q4_K_M 16.56, UD-Q4_K_XL 17.66;
  mmproj-F16 0.93.
  Source: https://huggingface.co/api/models/unsloth/Qwen3.8-27B-GGUF/tree/main?recursive=true
- Neither the Qwen card nor the Unsloth card says anything about 3-bit quality or 16 GB cards
  (could not verify the guide's claim that 3-bit is a good fit).
  Source: https://huggingface.co/unsloth/Qwen3.8-27B-GGUF
- A different route to the same model: `bonsai-2:27b` (8.3GB, ternary, derived from Qwen3.8-27B).

## 3. Candidates

### 3.0 KV-cache basis (calculated, to be confirmed on first load)

Formula: attention layers x 2 (K and V) x KV heads x head dim x 2 bytes (f16) per token. For the
hybrid and sliding-window models only full-attention layers grow with context. llama.cpp keeps a
trimmed sliding-window cache by default (`--swa-full` "default: false"). If a runtime does not trim,
Gemma 4 12B would need about 11 GB of KV at 32k and would not fit, so check `ollama ps`.
Sources: the `config.json` of each repo (`https://huggingface.co/<repo>/raw/main/config.json`) and
https://raw.githubusercontent.com/ggml-org/llama.cpp/master/tools/server/README.md

| Model | Basis from config.json | Bytes per token | 16k | 32k | 64k | 128k |
|---|---|---|---|---|---|---|
| Qwen3.5-4B, Qwen3.5-9B (and MiMo 9B) | 8 full layers of 32, 4 KV heads, head dim 256 | 32,768 | 0.54 | 1.07 | 2.15 | 4.29 |
| Qwen3.8-27B (and Bonsai 2 27B) | 16 full of 64, 4 KV heads, 256 | 65,536 | 1.07 | 2.15 | 4.29 | 8.59 |
| Qwen3.6-35B-A3B | 10 full of 40, 2 KV heads, 256 | 20,480 | 0.34 | 0.67 | 1.34 | 2.68 |
| Gemma 4 12B | 8 global (1 KV head, 512) + 40 sliding (8 heads, 256, window 1024 = 0.34 GB fixed) | 16,384 + fixed | 0.61 | 0.88 | 1.41 | 2.49 |
| Gemma 4 26B-A4B | 5 global (2 heads, 512) + 25 sliding (0.21 GB fixed) | 20,480 + fixed | 0.54 | 0.88 | 1.55 | 2.89 |
| gpt-oss-20b | 12 full of 24, 8 KV heads, 64 (sliding window 128) | 24,576 | 0.40 | 0.81 | 1.61 | 3.22 |
| Granite 4.1 3B | 40 layers, 8 KV heads, head dim 64 | 81,920 | 1.34 | 2.68 | 5.37 | 10.74 |
| Granite 4.1 8B | 40 layers, 8 KV heads, head dim 128 | 163,840 | 2.68 | 5.37 | 10.74 | n/a |

Fit = weights + KV + 1.5 GB overhead, against 13.0 to 13.7 GB. "Marginal" means it passes only
with 1.0 GB overhead or only against the 13.7 GB end.

### 3.1 Role 1: small and fast, tool calling, 1 to 4 GB

| | A (recommended) | B |
|---|---|---|
| Model | Qwen3.5-4B | Granite 4.1 3B |
| Ollama tag | `qwen3.5:4b-q4_K_M` | `granite4.1:3b` (= `granite4.1:3b-q4_K_M`) |
| Quant, size | Q4_K_M, 3.3GB | Q4_K_M, 2.1GB |
| Native context | 262,144 (Ollama lists 256K) | 131,072 (Ollama lists 128K) |
| Licence | Apache-2.0 | Apache-2.0 |
| Tools / vision / thinking | yes / yes / yes, switchable | yes / no / none |
| Fit at 32k | 3.3 + 1.07 + 1.5 = 5.9 GB, fits | 2.1 + 2.68 + 1.5 = 6.3 GB, fits |
| Fit at 64k | 3.3 + 2.15 + 1.5 = 7.0 GB, fits | 2.1 + 5.37 + 1.5 = 9.0 GB, fits |
| Tool evidence | vendor BFCL-V4 50.3, TAU2 79.9; Liquid's test: BFCL V4 55.12, MCP-Atlas 41.37 | vendor BFCL v3 60.80 |
| Risk | Ollama issue #14493 open | text only; older benchmark version |
| Sources | https://ollama.com/library/qwen3.5/tags , https://huggingface.co/Qwen/Qwen3.5-4B | https://ollama.com/library/granite4.1/tags , https://huggingface.co/ibm-granite/granite-4.1-8b |

Also considered: `lfm3:1.7b-q4_K_M` (1.1GB; best BFCL V4 in Liquid's own table at 71.39, but a
custom licence and a vendor warning against multi-step use); `nemotron-3-nano:4b-q4_K_M` (2.8GB,
NVIDIA Open Model License); `bonsai-2:4b` (1.6GB); `qwen3.5:2b-q4_K_M` (1.9GB). Gemma 4 E4B is
not proposed for tools: 6.6GB and the weakest tool scores in every table found (Tau2 42.2%,
MCP-Atlas 6.19).

### 3.2 Role 2: daily driver, dependable tools, fully on GPU, 32k or more

| | A (recommended) | B |
|---|---|---|
| Model | Qwen3.5-9B | Gemma 4 12B |
| Ollama tag | `qwen3.5:9b-q4_K_M` | `gemma4:12b-it-q4_K_M` (or `gemma4:12b-it-qat`) |
| Quant, size | Q4_K_M, 6.6GB | Q4_K_M 8.0GB (QAT 7.2GB) |
| Native context | 262,144 | 256K |
| Licence | Apache-2.0 | Apache-2.0 |
| Tools / vision / thinking | yes / yes / yes, switchable | yes / yes (audio on HF card) / yes, switchable |
| Fit at 32k | 6.6 + 1.07 + 1.5 = 9.2 GB, fits | 8.0 + 0.88 + 1.5 = 10.4 GB, fits |
| Fit at 64k | 6.6 + 2.15 + 1.5 = 10.3 GB, fits | 8.0 + 1.41 + 1.5 = 10.9 GB, fits |
| Fit at 128k | 6.6 + 4.29 + 1.5 = 12.4 GB, fits | 8.0 + 2.49 + 1.5 = 12.0 GB, fits if the sliding cache is trimmed |
| Tool evidence | vendor BFCL-V4 66.1, TAU2 79.1; Liquid's test: BFCL V4 62.83, MCP-Atlas 42.67 | vendor Tau2 69.0% |
| Risk | Ollama issue #14493 open | Ollama issue #18468 open |
| Sources | https://ollama.com/library/qwen3.5/tags , https://huggingface.co/Qwen/Qwen3.5-9B | https://ollama.com/library/gemma4/tags , https://huggingface.co/google/gemma-4-12B-it |

Headroom allows `qwen3.5:9b-q8_0` (10GB): 10 + 1.07 + 1.5 = 12.6 GB at 32k, fits.

Fallbacks and rejected options:

- `granite4.1:8b` (5.3GB, Apache-2.0, text only, no thinking, vendor BFCL v3 68.27): 16k is
  5.3 + 2.68 + 1.5 = 9.5 GB, 32k is 12.2 GB, 64k does not fit. A conservative text-only fallback.
- `mimo-v2.6:9b-q4_K_M` (6.6GB, MIT): same footprint as Qwen3.5-9B with better vendor agent scores
  (Toolathlon-Verified 35.2 vs 25.9). Worth an A/B test against Qwen3.5-9B.
- `gpt-oss:20b` (14GB): 14 + 0.40 + 1.5 = 15.9 GB at 16k, **fails**. As
  `unsloth/gpt-oss-20b-GGUF` `gpt-oss-20b-Q4_K_M.gguf` (11.62 GB) under llama-server: 16k is 13.0
  to 13.5 GB (marginal), 32k is 13.4 to 13.9 GB (marginal to failing). Also cannot disable
  thinking and has no vision. Not recommended as the daily driver on this card.
- `ministral-3:14b` (9.1GB, Apache-2.0, vision, tools): KV not calculated; a year old.

### 3.3 Role 3: strongest that fits

| | A: dense, all on GPU, Ollama | B: dense, standard 3-bit quant | C: MoE with experts in system RAM |
|---|---|---|---|
| Model | Bonsai 2 27B (ternary Qwen3.8-27B) | Qwen3.8-27B | Qwen3.6-35B-A3B |
| Where | Ollama `bonsai-2:27b` | HF `unsloth/Qwen3.8-27B-GGUF`, file `Qwen3.8-27B-UD-IQ3_XXS.gguf` | HF `unsloth/Qwen3.6-35B-A3B-GGUF`, file `Qwen3.6-35B-A3B-UD-Q4_K_M.gguf` (Ollama: `qwen3.6:35b-a3b`, 23GB) |
| Quant, size | Q2_0, 8.3GB | UD-IQ3_XXS, 10.93 GB | UD-Q4_K_M, 22.13 GB |
| Native context | 262K | 262,144 | 262,144 |
| Licence | Apache 2.0 | Apache-2.0 | Apache-2.0 |
| Tools / vision / thinking | yes / yes / yes | yes / yes with mmproj-F16 0.93 GB / yes, switchable | yes / yes with mmproj-F16 0.90 GB / yes, switchable |
| Fit | 16k: 8.3 + 1.07 + 1.5 = 10.9 GB. 32k: 8.3 + 2.15 + 1.5 = 12.0 GB, fits. 64k: 14.1 GB, fails | 16k: 10.93 + 1.07 + 1.0 to 1.5 = 13.0 to 13.5 GB, marginal, text only. 32k: 14.1 to 14.6 GB, fails | 32k: 22.13 + 0.67 + 1.5 = 24.3 GB total, so about 10.6 GB or more in system RAM (21 GB free). Fits as a split |
| Tool evidence | vendor BFCL v3 74.92 (FP16 76.74) | none for this quant | vendor TAU3 67.2, MCP-Atlas 62.8, SWE-bench Verified 73.4 |
| Risk | all quality numbers are the vendor's; needs a recent runtime ("stock builds from release b11556 onward") | 3-bit quality unpublished; no room for vision or more context | slower; Ollama's layer split is not expert-aware (could not verify) |
| Sources | https://ollama.com/library/bonsai-2/tags , https://huggingface.co/prism-ml/Ternary-Bonsai-2-27B-gguf | https://huggingface.co/api/models/unsloth/Qwen3.8-27B-GGUF/tree/main?recursive=true | https://huggingface.co/api/models/unsloth/Qwen3.6-35B-A3B-GGUF/tree/main?recursive=true , https://huggingface.co/Qwen/Qwen3.6-35B-A3B |

Notes:

- llama-server has the flags option C needs: `-cmoe, --cpu-moe` ("keep all Mixture of Experts
  (MoE) weights in the CPU") and `-ncmoe, --n-cpu-moe N`. Thinking: `--reasoning-budget 0` or
  `--chat-template-kwargs "{\"enable_thinking\":false}"`.
  Source: https://raw.githubusercontent.com/ggml-org/llama.cpp/master/tools/server/README.md
- Unsloth warning for Qwen3.6 GGUFs: "Do NOT use CUDA 13.2 as you may get gibberish outputs."
  Source: https://unsloth.ai/docs/models/qwen3.6
- Smaller MoE alternative: `gemma4:26b-a4b-it-qat` (16GB): 16 + 0.88 + 1.5 = 18.4 GB, about 5 GB
  in system RAM. But its vendor Tau2 (68.2%) is below Gemma 4 12B (69.0%), so it buys little for
  tool work.
- Fully-on-GPU MoE at 2-bit: `Qwen3.6-35B-A3B-UD-IQ2_M.gguf` 11.52 GB + 0.67 + 1.0 to 1.5 = 13.2
  to 13.7 GB at 32k, marginal.
- Not fitting: `qwen4:35b-a3b` (37GB), `muse-glimmer:30b` (18GB, dense), `inkling-2-mini:26b-a5b`
  (19GB to 20GB), `lfm2.5:24b` (15GB).

### 3.4 Role 4: vision

Covered by roles 1 to 3: every Qwen3.5 / 3.6 / 3.8 and Gemma 4 tag on Ollama lists "Text, Image"
input. No extra download through Ollama. Under llama-server, add the repo's `mmproj-F16.gguf`
(Qwen3.5-4B 0.67 GB, Qwen3.5-9B 0.92 GB, Gemma 4 12B 0.18 GB).
Sources: the tag pages and tree listings above.

### 3.5 Role 5: small base for fine-tuning with Unsloth

| | A (recommended) | B |
|---|---|---|
| Repo | `unsloth/Qwen3.5-4B` | `unsloth/gemma-4-E4B-it` (pre-quantised: `unsloth/gemma-4-E4B-it-unsloth-bnb-4bit`) |
| Weights | safetensors, 9.32 GB | safetensors, 15.99 GB (bnb-4bit repo: 10.96 GB) |
| Gated | no | no |
| Licence | Apache-2.0 | Apache-2.0 |
| Parameters | 4.66B | 8.0B stored (4.5B effective) |
| Unsloth guidance | "It is not recommended to do QLoRA (4-bit) training on the Qwen3.5 models"; bf16 LoRA on 4B needs 10 GB VRAM; "Please use `transformers v5`" | "It is recommended to train E4B QLoRA rather than E2B LoRA"; "E4B requires 10GB VRAM" (the same page later says "E4B LoRA requires 17GB VRAM") |
| Fits 15.3 GB | yes (bf16 LoRA, 10 GB) | yes as QLoRA (10 GB); 16-bit LoRA (17 GB) does not |
| Sources | https://huggingface.co/api/models/unsloth/Qwen3.5-4B , https://unsloth.ai/docs/models/qwen3.5/fine-tune | https://huggingface.co/api/models/unsloth/gemma-4-E4B-it , https://unsloth.ai/docs/models/gemma-4/train |

- If the requirement is literally 4-bit QLoRA, B is the option Unsloth endorses. A is LoRA in
  bf16 (same adapter workflow, more VRAM). The 9B class is out: Qwen3.5-9B bf16 LoRA needs 22 GB.
- `unsloth/Qwen3.5-4B-unsloth-bnb-4bit` does not exist (HF API 401).
- Conservative fallback, plain dense transformer, standard QLoRA: `unsloth/Qwen3-4B-Instruct-2507`
  (Apache-2.0, not gated, 4.02B parameters; `Qwen/Qwen3-4B-Instruct-2507` safetensors 8.04 GB).
  Previous generation. Source: https://huggingface.co/api/models/unsloth/Qwen3-4B-Instruct-2507
- Windows: Unsloth documents a PowerShell installer (`irm https://unsloth.ai/install.ps1 | iex`);
  no other Windows training notes were found (could not verify native Windows training details).

### 3.6 Role 6: 4B-class, non-gated, for Heretic

Heretic facts: PyPI `heretic-llm` 2.1.0, uploaded 2026-11-08, Python >= 3.10, licence
AGPL-3.0-or-later, depends on torch, transformers ~5.18, bitsandbytes ~0.50, peft, optuna. "Heretic
supports most dense models, including many multimodal models, several different MoE architectures,
and many modern hybrid models." VRAM rule of thumb: "about 2.5 GB of VRAM per billion model
parameters", "about 10 GB" for a 4B model; 4-bit loading via `quantization = bnb_4bit`. No HF token
is needed unless uploading. The GitHub repo `p-e-w/heretic` is **archived** (archived=true, last
push 2026-11-28); homepage is heretic-project.org. Windows support is not stated (could not verify).
Sources: https://pypi.org/pypi/heretic-llm/json , https://pypi.org/project/heretic-llm/ ,
https://heretic-project.org/tutorial , https://api.github.com/repos/p-e-w/heretic

| | A (recommended) | B |
|---|---|---|
| Repo | `Qwen/Qwen3.5-4B` (identical weights: `unsloth/Qwen3.5-4B`) | `Qwen/Qwen3-4B-Instruct-2507` |
| Why | It is the example in Heretic's own tutorial: `heretic Qwen/Qwen3.5-4B` (about 2 hours for 100 trials on an RTX 3060) | It is the example in Heretic's README: "On an RTX 3090 ... takes about 30-40 minutes" |
| Weights | safetensors, 9.32 GB | safetensors, 8.04 GB |
| Gated | no | no |
| Licence | Apache-2.0 (permits modification and redistribution) | Apache-2.0 |
| VRAM | about 10 GB by the rule of thumb, fits | about 10 GB, fits |
| Sources | https://heretic-project.org/tutorial , https://huggingface.co/api/models/Qwen/Qwen3.5-4B | https://github.com/p-e-w/heretic , https://huggingface.co/api/models/Qwen/Qwen3-4B-Instruct-2507 |

Choosing A for both roles 5 and 6 means one 9.32 GB download serves both.

## 4. Tool-calling reliability evidence

No current, independent ranking covers the late-2026 small models. What exists:

### 4.1 Berkeley Function Calling Leaderboard (independent, but stale)

BFCL V4, last updated 2026-04-12. It predates Qwen3.5 results, Gemma 4, Granite 4.1 and the rest.
Open small models, overall accuracy (FC = native function calling):

| Rank | Model | Overall |
|---|---|---|
| 25 | Nanbeige4-3B-Thinking-2511 (FC) | 51.40% |
| 29 | Qwen3-32B (FC) | 48.71% |
| 34 | xLAM-2-8b-fc-r (FC) | 46.68% |
| 39 | Qwen3-8B (FC) | 42.57% |
| 41 | Qwen3-30B-A3B-Instruct-2507 (FC) | 41.39% |
| 42 | xLAM-2-3b-fc-r (FC) | 41.22% |
| 43 | Qwen3-14B (FC) | 41.03% |
| 51 | Mistral-small-2506 (FC) | 37.15% |
| 54 | Qwen3-4B-Instruct-2507 (FC) | 35.68% |
| 66 | Gemma-3-12b-it (Prompt) | 30.43% |
| 70 | Phi-4 (Prompt) | 28.79% |
| 81 | Granite-3.1-8B-Instruct (FC) | 27.10% |
| 85 | Llama-3.1-8B-Instruct (Prompt) | 25.83% |
| 98 | Llama-3.2-3B-Instruct (FC) | 21.95% |
| 105 | Ministral-8B-Instruct-2410 (FC) | 11.10% |

Sources: https://gorilla.cs.berkeley.edu/data_overall.csv , https://gorilla.cs.berkeley.edu/leaderboard.html

### 4.2 Vendor-reported numbers (each vendor's own harness; not comparable across rows)

- Qwen (own card): BFCL-V4 Qwen3.5-9B 66.1, Qwen3.5-4B 50.3, Qwen3-30B-A3B-Thinking 42.4.
  TAU2-Bench: 9B 79.1, 4B 79.9. Source: https://huggingface.co/Qwen/Qwen3.5-4B
- Liquid AI (the only table found that compares the current small models side by side):

  | Benchmark | LFM3 1.7B | LFM2.5 2.6B | MiniCPM5 2B | Gemma 4 E4B | Qwen3.5 4B | Qwen3.5 9B |
  |---|---|---|---|---|---|---|
  | BFCL V4 | 71.39 | 55.89 | 62.65 | 48.25 | 55.12 | 62.83 |
  | ToolSandbox | 80.36 | 78.04 | 68.16 | 69.27 | 75.40 | 76.41 |
  | MCP-Atlas | 32.57 | 16.45 | 26.38 | 6.19 | 41.37 | 42.67 |
  | tau3-bench (4 domains) | 68.01 | 56.77 | 69.44 | 33.53 | 65.98 | 67.11 |
  | LiveClaw | 45.60 | 14.70 | 30.37 | 20.36 | 19.94 | 35.77 |

  Served with vLLM in BF16, not quantised GGUFs. Source: https://huggingface.co/LiquidAI/LFM3-1.7B
- IBM: BFCL v3 Granite 4.1 3B 60.80, 8B 68.27, 30B 73.68.
  Source: https://huggingface.co/ibm-granite/granite-4.1-8b
- Google: Tau2 Gemma 4 31B 76.9%, 12B 69.0%, 26B A4B 68.2%, E4B 42.2%, E2B 24.5%.
  Source: https://huggingface.co/google/gemma-4-12B-it
- Prism ML, effect of quantisation on tool calling (Qwen3.8-27B, BFCL v3): FP16 76.74,
  UD-Q4_K_XL 75.05, IQ2_XXS 70.28, Bonsai 2 ternary 74.92.
  Source: https://huggingface.co/prism-ml/Ternary-Bonsai-2-27B-gguf
- Xiaomi: Toolathlon-Verified MiMo-V2.6 9B 35.2 vs Qwen3.5-9B 25.9.
  Source: https://ollama.com/library/mimo-v2.6
- Nanbeige: Toolathlon-verified Nanbeige4.3-3B 64.80 vs Qwen3.5 9B 26.85, LFM3 1.7B 1.85
  (a five-day-old model's own claim). Source: https://huggingface.co/Nanbeige/Nanbeige4.3-3B

Reading across them: Qwen3.5 (4B and 9B) is consistently mid-to-top on tool use in other vendors'
tables; Gemma 4 E4B is consistently last; LFM3 leads single-call formatting (BFCL) but its vendor
warns against multi-step work.

### 4.3 Runtime statements (primary)

- Ollama's tool-calling docs rank nothing and recommend no model; every example uses `qwen3`.
  Source: https://docs.ollama.com/capabilities/tool-calling
- llama.cpp: tool calling needs `--jinja` (now "default: enabled"). Templates without a native
  handler fall back to "Generic", which "may consume more tokens and be less efficient than a
  model's native format". "Beware of extreme KV quantizations (e.g. `-ctk q4_0`), they can
  substantially degrade the model's tool calling performance." Parallel calls are "disabled by
  default" (`"parallel_tool_calls": true`). The doc names GPT-OSS and Granite 4.1 but not Qwen 3.x
  or Gemma 4. Source: https://github.com/ggml-org/llama.cpp/blob/master/docs/function-calling.md
- Unsloth: "Tool-calling improved following our chat template fixes" (Qwen3.5); "we improved
  parsing nested objects to make tool calling succeed more" (Qwen3.6).
  Sources: https://unsloth.ai/docs/models/qwen3.5 , https://unsloth.ai/docs/models/qwen3.6

### 4.4 Ollama issue tracker (primary, state checked 2026-12-13)

| Issue | State | Title |
|---|---|---|
| ollama#14493 | open (2026-02-27) | Qwen 3.5 27B: Tool calling completely non-functional and repetition penalties silently ignored |
| ollama#14745 | closed 2026-03-27 | qwen3.5:9b sometimes prints out tool call instead of executing it |
| ollama#18468 | open (2026-09-15) | gemma4 renderer drops tool parameters named `description`, `type`, `properties`, `required` or `nullable` |
| ollama#15241 | closed 2026-04-03 | gemma4:31b - Tool Call Fails |

On #14493 a collaborator disputed "completely non-functional" and showed a working call; several
fixes were merged (PR #14603, releases 0.17.6 and 0.19.0 are cited by users) but the issue is still
open. Source: https://github.com/ollama/ollama/issues/14493 ; states from
`https://api.github.com/repos/ollama/ollama/issues/<n>`

### 4.5 Older or secondary (context only)

- Docker, 2025-06-30, 21 models, 3,570 tests: best local were qwen3:14B-Q4_K_M (F1 0.971) and
  qwen3:8B-Q4_K_M (0.919); llama3.1:8B 0.793 to 0.835; gemma3:4B 0.733; llama-xlam:8B 0.570.
  Quantised vs unquantised showed "no significant difference". Previous generation of models.
  Source: https://www.docker.com/blog/local-llm-tool-calling-a-practical-evaluation/
- Search results not opened and therefore unverified: third-party reports of Qwen3.5 tool-call
  parse failures in other clients (zeroclaw#3079, litellm#24091, opencode#20995) and a blog on the
  Gemma 4 renderer bug. Treat as leads only.

## 5. Recommended set and download total

| Role | Pick | Size (GB) |
|---|---|---|
| 1 small/fast | `qwen3.5:4b-q4_K_M` | 3.3 |
| 1 alternate | `granite4.1:3b` | 2.1 |
| 2 daily driver | `qwen3.5:9b-q4_K_M` | 6.6 |
| 2 alternate | `gemma4:12b-it-q4_K_M` | 8.0 |
| 3 strongest on GPU | `bonsai-2:27b` | 8.3 |
| 3 MoE split | `Qwen3.6-35B-A3B-UD-Q4_K_M.gguf` | 22.13 |
| 4 vision | covered by the above | 0 |
| 5 + 6 fine-tune and Heretic base | `unsloth/Qwen3.5-4B` safetensors | 9.32 |
| **Total** | | **59.75** |

Primary picks only (no alternates): 3.3 + 6.6 + 8.3 + 22.13 + 9.32 = 49.65 GB.

Swaps that stay within 60 GB: replace `bonsai-2:27b` with `Qwen3.8-27B-UD-IQ3_XXS.gguf` (10.93)
only by dropping `granite4.1:3b` and using `gemma4:12b-it-qat` (7.2): 3.3 + 6.6 + 7.2 + 10.93 +
22.13 + 9.32 = 59.48 GB.

## 6. Could not verify

- Whether Ollama places MoE expert tensors in system RAM selectively (only llama-server's
  `--cpu-moe` flags are documented).
- Quality of any 3-bit quant of Qwen3.8-27B (no published numbers found).
- The "32 GB+ system RAM" claim for Qwen3.6-35B-A3B.
- Default thinking state of Qwen3.5 small models in Ollama (Qwen and Unsloth disagree).
- KV-cache sizes (calculated here, not measured); LFM3, Nemotron and Ministral KV not calculated.
- Licences for Nemotron 3.5 Lightning and Ornith 1.5 (not stated on their Ollama pages).
- Heretic on native Windows; Unsloth training on native Windows beyond the installer.
- Whether `ollama run hf.co/unsloth/Qwen3.8-27B-GGUF:UD-IQ3_XXS` works (Unsloth's card prints the
  command form; Unsloth's Qwen3.5 guide says Qwen3.5 GGUFs do not work in Ollama).
- Tokens-per-second on this GPU for any candidate.
