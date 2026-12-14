# Runtimes, quantization and runtime levers for this machine

Researched 2026-12-13. Target: Windows 10 Pro 22H2 x64, Ryzen 7 9700X (8C/16T, AVX-512), 32 GB DDR5
(about 21 GB free), RTX 5060 Ti 16 GB (about 15.3 GB VRAM free), NVMe. No WSL distro, no Docker.
One user, one model at a time, chat plus tool-calling agents.

Conventions: every fact carries its source URL. "Could not verify" means no primary source was
found in the timebox. "Unverified, from memory" means the value is recalled, not fetched.
"Vendor claim" means the publisher measured its own product. Version/date facts were read from
the GitHub Releases API, raw repo files or official docs on 2026-12-13.

---

## A. Runtimes

### A.1 Ollama

- Version: v0.40.22, published 2026-12-05 (https://github.com/ollama/ollama/releases, API `published_at`).
- Engine: since v0.30.0 (13 May; year 2026 inferred, the page shows no year) "improved compatibility and performance using llama.cpp"
  (https://github.com/ollama/ollama/releases/tag/v0.30.0); current releases bump the bundled
  engine explicitly: "bump llama-server" (v0.40.19), "llama.cpp: version bump b12973" (v0.40.21)
  (https://github.com/ollama/ollama/releases). So on this PC Ollama is a manager around llama.cpp
  that lags upstream by days to weeks. A separate MLX engine handles safetensors
  (https://github.com/ollama/ollama/blob/main/docs/development.md).
- Best at: zero-config install, curated model library, pull/run UX, `keep_alive` lifecycle,
  one stable local API. Library gets new models fast (Qwen4-35B-A3B added in v0.40.21, 2026-12-04).
- Windows: native. "Windows 10 22H2 or newer", NVIDIA driver 551.61+, installs per-user without
  admin; a standalone `ollama-windows-amd64.zip` exists "for embedding Ollama in existing
  applications" (https://docs.ollama.com/windows). RTX 5060 Ti is on the supported list
  (compute capability 12.0) (https://docs.ollama.com/gpu).
- Formats: own registry blobs; imports GGUF (single or split, "Ollama does not quantize GGUF
  models during import") and safetensors directories (https://docs.ollama.com/import).
- Tool calling: supported on `/api/chat` with streaming, parallel calls and thinking
  (https://docs.ollama.com/capabilities/tool-calling); also via OpenAI-compatible `tools`
  (https://docs.ollama.com/api/openai-compatibility). Reliability: per-model parser fixes still
  ship in point releases ("Gemma 4 tool calls changes" v0.40.20; Qwen4 thinking levels v0.40.22),
  so behaviour depends on Ollama's per-model support. No independent cross-runtime tool-call
  benchmark found: could not verify a ranking.
- Licence: MIT (https://github.com/ollama/ollama/blob/main/LICENSE).
- API for third-party apps: yes. Native `/api/chat`, `/api/generate`, `/api/ps`, `/api/tags`,
  `/api/pull`, `/api/show`; OpenAI `/v1/chat/completions`, `/v1/responses` (stateless only);
  Anthropic compatibility (https://docs.ollama.com/llms.txt, https://docs.ollama.com/api/openai-compatibility).
- Gotchas for this machine:
  - Default context is VRAM-tiered: "< 24 GiB VRAM: 4k context". Agents "should be set to at
    least 64000 tokens" (https://docs.ollama.com/context-length). A 16 GB card gets 4k unless
    the app sets `OLLAMA_CONTEXT_LENGTH`, per-request `options.num_ctx`, or a Modelfile.
  - The OpenAI endpoint cannot set context per request; needs a Modelfile `PARAMETER num_ctx`
    (https://docs.ollama.com/api/openai-compatibility).
  - KV-cache type and flash attention are global server env vars, not per model (https://docs.ollama.com/faq).
  - No MoE-experts-in-RAM control (section C.5).
  - `num_gpu` is no longer in the documented Modelfile parameter table or the API `ModelOptions`
    schema (schema allows additional properties) (https://docs.ollama.com/modelfile,
    https://docs.ollama.com/api/chat). Whether it still works: could not verify officially; one
    user reports `num_gpu 99` working on 0.30.0 (https://github.com/ollama/ollama/issues/11772).

### A.2 llama.cpp `llama-server` (single-model and router mode)

- Version: semver tag v1.1.1 (version-bump commit 2026-12-04; `CMakeLists.txt` 1.1.1); v1.0.0
  announced 2026-11-13 with a stable-C-API commitment (https://huggingface.co/blog/ggml-org/llama-cpp-v1).
  Nightly build b13171, 2026-12-11 (https://github.com/ggml-org/llama.cpp/releases). GitHub
  Releases contain only nightlies; versioned releases are git tags consumed by the installer and
  package managers (https://github.com/ggml-org/llama.cpp/blob/master/docs/release.md).
- Best at: exposing every lever in section C as a documented flag, newest model support first
  (Qwen4 support "is in mainline llama.cpp from ggml-org/llama.cpp#33626 onwards",
  https://unsloth.ai/docs/models/qwen4), lowest overhead, and now built-in multi-model management.
- Windows: native prebuilt zips per nightly: `llama-b13171-bin-win-cuda-13.5-x64.zip` and
  `-cuda-12.4-x64.zip` plus `cudart-llama-bin-win-cuda-*-x64.zip` runtime DLL bundles; also Vulkan
  and CPU builds (https://github.com/ggml-org/llama.cpp/releases). Installer:
  `irm https://llama.app/install.ps1 | iex`; winget workflow exists
  (https://github.com/ggml-org/llama.cpp/blob/master/README.md). Which CUDA build suits RTX 50:
  unverified, from memory, Blackwell (sm_120) needs CUDA 12.8+, so prefer the CUDA 13.5 zip.
- Formats: GGUF only.
- Tool calling: OpenAI-style function calling, `--jinja` is enabled by default; native format
  handlers plus a "Generic" fallback that "may consume more tokens and be less efficient";
  parallel calls are opt-in per request (`"parallel_tool_calls": true`)
  (https://github.com/ggml-org/llama.cpp/blob/master/docs/function-calling.md,
  https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md). Reliability depends
  on the GGUF's embedded chat template; historical 500 "failed to parse" reports exist
  (https://github.com/ggml-org/llama.cpp/issues/12279). The server can also host MCP servers
  (stdio) and built-in file/shell tools (`--tools`, off by default) (server README).
- Licence: MIT (README badge).
- API: yes. OpenAI `/v1/chat/completions`, `/v1/completions`, `/v1/responses`, `/v1/embeddings`,
  `/v1/models`; Anthropic `/v1/messages` and `/v1/messages/count_tokens`; native `/health`,
  `/props`, `/slots`, `/metrics`, `/tokenize`, `/apply-template` (server README).
- Router / multi-model mode (server README, "Using multiple models"):
  - Start `llama-server` with no model. Sources: HF cache, `--models-dir`, or `--models-preset file.ini`
    (per-model sections whose keys are CLI flags, e.g. `c`, `n-gpu-layers`, `n-cpu-moe`).
  - Requests route on the `"model"` field; autoload is on (`--no-models-autoload` to disable,
    or `?autoload=false` per request).
  - `--models-max N` (default 4, LRU eviction); `--models-memory-margin N` unloads LRU models
    until the new one fits with N MiB free per device.
  - `POST /models/load`, `POST /models/unload` (`?wait=1` returns after the process exits),
    `GET /models` (status plus a `memory` block with `min`/`max`/`effective` bytes per device for
    model, context and compute), `GET /models/sse` (load/download progress events).
  - Each model is a child `llama-server` process, so a crash or unload fully frees VRAM.
  - `llama service start|status|stop` runs a background router; on Windows its config/socket live
    in `%APPDATA%\llama.cpp`.
- Auto-fit: `--fit on` is the default and "adjust[s] unset arguments to fit in device memory",
  with `--fit-target` (default 1024 MiB margin) and `--fit-ctx` (default minimum 4096) (server README).

### A.3 LM Studio

- Version: 0.4.31 (build 1), 2026-12-09 (https://lmstudio.ai/download, https://lmstudio.ai/changelog/lmstudio).
  The site now leads with "Bionic", "LM Studio's agent for open models" (Bionic 1.2.6, 2026-12-09)
  running on "the LM Studio runtime, with MLX and llama.cpp under the hood" (https://lmstudio.ai/, https://lmstudio.ai/changelog).
- Best at: GUI model management with per-model load settings, quick llama.cpp engine updates
  (0.4.30/0.4.31 added Qwen4 lazy-read table handling within days), per-model engine/version
  overrides (0.4.29).
- Windows: native; "x64/ARM64 Windows PCs" (docs text in https://lmstudio.ai/llms.txt).
- Formats: GGUF via llama.cpp; MLX on Apple Silicon only (https://lmstudio.ai/docs).
- Tool calling: "native" support (hammer badge) for some families versus "default" fallback using a
  custom system prompt; "Smaller models and models that were not trained for tool use may output
  improperly formatted tool calls", in which case the text is returned in `message.content`
  (https://lmstudio.ai/docs/developer/openai-compat/tools).
- Licence: proprietary terms of use (version dated August 23, 2026). They prohibit "sublicense,
  distribute, sell" and "integrate the Software with other software other than through Company
  published interfaces" (https://lmstudio.ai/terms). Free plan includes local models; paid plans
  add cloud usage (https://lmstudio.ai/pricing). An app can talk to it but cannot bundle it.
- API: yes. OpenAI-compatible (chat completions, responses, embeddings, models), Anthropic-compatible
  Messages, native REST `/api/v1/*` (chat, list, load, unload, download), TypeScript and Python
  SDKs, `lms` CLI, headless `llmster` daemon (https://lmstudio.ai/docs/developer).
- Lifecycle: JIT loading on first request; JIT-loaded models default to a 60 minute idle TTL;
  Auto-Evict (default on) keeps at most one JIT model loaded ("Idle TTL and Auto-Evict" page,
  read from https://lmstudio.ai/llms.txt; that page text dates from 0.3.9, current behaviour not re-checked).
- MoE: load setting "Force Model Expert Weights onto CPU", "the same underlying technology as
  llama.cpp's --n-cpu-moe" (https://lmstudio.ai/blog/lmstudio-v0.3.23, 2025-08-12). Current UI
  wording in 0.4.x: could not verify.

### A.4 vLLM

- Version: v0.35.0, 2026-12-08 (https://github.com/vllm-project/vllm/releases).
- Best at: multi-user, batched GPU serving of safetensors models. Unverified, from memory; not
  relevant to a one-user desktop.
- Windows: not supported. "vLLM does not support Windows natively"; the documented route is WSL
  (https://docs.vllm.ai/en/latest/getting_started/installation/gpu/). This PC has no WSL distro
  and no Docker, so vLLM cannot run here without changing the machine.
- Formats: HF safetensors; AWQ, GPTQ, bitsandbytes, llm-compressor (FP8, INT4 W4A16, INT8),
  compressed-tensors NVFP4 (https://docs.vllm.ai/en/latest/features/quantization/). GGUF is
  "highly experimental and under-optimized" (https://docs.vllm.ai/en/latest/features/quantization/gguf/).
- Tool calling: `--enable-auto-tool-choice --tool-call-parser <name>` (parsers include `hermes`,
  `qwen3_xml`, `qwen4`, `mistral`, `openai`...). Named/required tool choice is constrained by
  structured outputs: "You are guaranteed a validly-parsable function call - not a high-quality
  one." In auto mode "arguments may occasionally be malformed"
  (https://docs.vllm.ai/en/latest/features/tool_calling/).
- Licence: Apache-2.0 (https://github.com/vllm-project/vllm/blob/main/LICENSE).
- API: OpenAI-compatible server (same docs).

### A.5 ExLlamaV3 with TabbyAPI

- Versions: ExLlamaV3 v1.7.4, 2026-12-13 (three releases in five days: 1.7.2 on 12-09, 1.7.3 on
  12-12) (https://github.com/turboderp-org/exllamav3/releases). TabbyAPI has no tagged releases;
  it "is marked as rolling release"; last commit 2026-12-13 (https://github.com/theroyallab/tabbyAPI).
- Best at: GPU-only inference with EXL3 at arbitrary bits per weight, 2-8 bit KV-cache
  quantization, dynamic batching, speculative decoding, and CPU offloading that "Allows large
  MoE models to run with limited GPU resources. AVX2 and AVX512 support"
  (https://github.com/turboderp-org/exllamav3/blob/master/README.md).
- Windows: native. "NVIDIA (CUDA, Linux and Windows): Turing (sm_75) and newer"; release assets
  include `exllamav3-1.7.4+cu128.torch2.10.0-cp31x-win_amd64.whl`; needs `triton-windows`
  (README, releases). TabbyAPI: "On Windows, use start.bat"; first run builds a venv and installs
  PyTorch (https://github.com/theroyallab/tabbyAPI/blob/main/README.md). Cost: a multi-GB Python
  environment, not a single binary.
- Formats: EXL3 ("Highly recommended") and FP16/BF16 HF checkpoints (TabbyAPI README). No GGUF.
- Tool calling: "OAI style tool/function calling"; `tool_format: auto` scores known formats
  against the chat template; if none matches "the server warns and tool calls are not parsed";
  "Older Mistral models tend to have unreliable tool calling support"
  (https://github.com/theroyallab/tabbyAPI/blob/main/docs/10.-Tool-Calling.md).
- Licence: ExLlamaV3 MIT (https://github.com/turboderp-org/exllamav3/blob/master/LICENSE);
  TabbyAPI AGPL-3.0 (https://github.com/theroyallab/tabbyAPI/blob/main/LICENSE).
- API: OpenAI-compatible at `http://127.0.0.1:5000/v1` with a generated API key, model
  load/unload, HF download (TabbyAPI README). Self-description: "a hobby project made for a small
  amount of users. It is not meant to run on production servers."

### A.6 Unsloth Studio / Unsloth Desktop

- Version: v0.1.934-beta, 2026-12-12; releases are near-daily (932 on 12-10, 933 on 12-11)
  (https://github.com/unslothai/unsloth/releases). Labelled Beta (https://unsloth.ai/docs/new/studio).
- Best at: no-code fine-tuning plus running the same publisher's Dynamic GGUFs with automatic
  offload/fit settings. Inference is "powered by llama.cpp" (same doc); optional extra engines
  "ExLlamaV3 for EXL3 and Strata for GGUF" appeared 2026-12-04/08 (https://unsloth.ai/docs/new/changelog).
- Windows: native. Desktop installer (`Unsloth-Desktop-Windows-x64.exe`), `winget install --id
  UnslothAI.Unsloth -e`, or `irm https://unsloth.ai/install.ps1 | iex`
  (https://unsloth.ai/docs/get-started/install/windows-installation).
- Formats: GGUF, safetensors, MLX (Mac), NVFP4, EXL3 via the optional engine (https://unsloth.ai/docs/models/qwen4).
- Tool calling: vendor claims "self-healing tool calling" that "auto-fixes malformed or broken
  tool-calls by 50%" and "30% to 80% more accurate" tool calls (https://unsloth.ai/docs/new/studio/chat).
  Not independently verified; an issue shows a case where the same GGUF worked directly but
  failed through Studio (https://github.com/unslothai/unsloth/issues/4999).
- Licence: dual. "The core Unsloth package remains licensed under Apache 2.0, while certain
  optional components, such as the Unsloth UI are licensed AGPL-3.0" (https://unsloth.ai/docs/new/studio).
- API: yes. Loaded models "are exposed as an authenticated API via llama-server"; one port serves
  Anthropic `/v1/messages` and OpenAI `/v1/chat/completions` and `/v1/responses`, with an
  `sk-unsloth-...` key; CLI `unsloth run --model <repo>:<quant>` (https://unsloth.ai/docs/basics/api).

### A.7 Recommendation for an app on this machine

| Runtime | Role | Why |
|---|---|---|
| llama.cpp `llama-server` in router mode, pinned to a v1.x tag or a known-good bNNNN | Primary | Native Windows CUDA zips, MIT, single binary. Every lever in section C is a per-model flag settable from a preset file: context, `-ctk/-ctv`, `--n-cpu-moe`, `--moe-cache-mib`, speculative decoding, idle sleep. Router API gives load/unload/progress plus per-device memory estimates, which is exactly what a probe-and-fit app needs. Newest architectures land here first. |
| Ollama | Secondary | Many users already have it and its model library; simple API with `keep_alive` and `/api/ps`; MIT; embeddable zip. But it is llama.cpp behind a wrapper with fewer controls: 4k default context on this card, global-only KV type, no MoE-in-RAM control. Use it as "works out of the box", and as a model source. |
| LM Studio | Optional adapter only | Good API (load/unload/TTL) but proprietary: the terms forbid redistribution and integration other than through published interfaces. Detect and talk to it if the user runs it; do not depend on it. |
| ExLlamaV3 + TabbyAPI | Skip for v1, revisit | Works natively on Windows and is the only EXL3 runner, but needs a Python/PyTorch environment, AGPL server, rolling releases three times a week, EXL3-only model supply. Quality-per-bit evidence is published as charts only (section B.5). |
| Unsloth Studio | Skip as a runtime; use its GGUFs | It is a competing desktop app (beta, daily releases, AGPL UI) wrapping llama-server. Its Dynamic GGUFs and model docs are the best-documented quant source. |
| vLLM | Skip | Linux only; no WSL or Docker here; GGUF support experimental. |

---

## B. Quantization

Bits per weight (bpw) below are measured file layouts where a source gives them; standard-recipe
bpw for K-quants (Q4_K_M about 4.8, Q5_K_M about 5.7, Q6_K about 6.6) are unverified, from memory.
Q8_0 is 8.5 and Q4_0 is 4.5 bits per value (table in https://github.com/ggml-org/llama.cpp/pull/7412).

### B.1 GGUF K-quants: Q4_K_M, Q5_K_M, Q6_K, Q8_0

- What: llama.cpp block quantization mixing bit widths across tensors; made with `llama-quantize`.
  Published by nearly everyone: bartowski, unsloth, lmstudio-community, ggml-org, Ollama's library.
- Runtime compatibility: any llama.cpp-based runtime (llama-server, Ollama, LM Studio, Unsloth);
  the runtime must be at least as new as the build that created the file for new architectures
  ("made with llama.cpp release b13119 ... you'll need that release or newer",
  https://huggingface.co/bartowski/ukisai_Swift-Qwen4-35B-A3B-GGUF).
- Evidence 1, Gemma 3 27B, 5-shot MMLU, Unsloth's own harness, BF16 = 71.5
  (https://unsloth.ai/docs/basics/dynamic-3.0-ggufs):

  | Quant | MMLU | GB |
  |---|---|---|
  | Q8_0 | 71.60 | 26.74 |
  | Q6_K | 71.87 | 20.64 |
  | Q5_K_M | 71.77 | 17.95 |
  | Q4_K_M | 71.23 | 15.41 |
  | Q3_K_M | 70.70 | 12.51 |
  | IQ3_XXS | 68.27 | 10.07 |
  | Q2_K | 68.50 | 9.78 |
  | IQ2_XXS | 59.20 | 7.31 |
  | IQ1_M | 48.10 | 6.51 |

  Reading: Q4_K_M to Q8_0 are within about 0.6 points of each other and of BF16; the drop starts
  at 3 bits and falls off a cliff below about 2.5.
- Evidence 2, Qwen3.5-35B-A3B, KL divergence versus BF16, lower is better
  (https://unsloth.ai/docs/models/qwen3.5/gguf-benchmarks):

  | Publisher / quant | GB | PPL | KLD 99.9% | Mean KLD |
  |---|---|---|---|---|
  | Unsloth Q8_K_XL | 36.04 | 6.5352 | 0.1033 | 0.0026 |
  | Unsloth Q6_K_XL | 28.22 | 6.5392 | 0.1437 | 0.0041 |
  | Unsloth Q5_K_XL | 23.22 | 6.5489 | 0.2360 | 0.0069 |
  | bartowski Q5_K_M | 23.11 | 6.5828 | 0.3549 | 0.0106 |
  | bartowski Q4_K_M | 19.77 | 6.6097 | 0.5771 | 0.0182 |
  | Unsloth Q4_K_M | 18.49 | 6.6053 | 0.5478 | 0.0192 |
  | bartowski IQ4_XS | 17.42 | 6.6234 | 0.7265 | 0.0234 |
  | Unsloth Q3_K_M | 15.54 | 6.7320 | 0.9726 | 0.0324 |
  | Unsloth IQ3_XXS | 13.12 | 6.7829 | 1.5296 | 0.0501 |
  | Unsloth Q2_K_XL | 12.04 | 7.0438 | 2.9092 | 0.0970 |
  | Unsloth IQ2_XXS | 9.09 | 7.7160 | 4.2221 | 0.1846 |

  Reading: each step down from Q8 roughly 1.5-2x the mean KLD; Q4 to Q3 is about 1.7-2.6x and
  Q3 to Q2 another 2-3x. Caveat from the same page: "Perplexity and KLD can be misleading as
  they're highly influenced by calibration."

### B.2 imatrix and I-quants (IQ3_*, IQ4_*)

- What: an importance matrix computed from calibration text weights the rounding error
  (applies to K-quants too); IQ types are a different, denser encoding for 4 bits and below.
- Who: bartowski ("All quants made using imatrix option", calibration corpus now rendered through
  the model's own chat template with tool-calling and reasoning conversations:
  https://huggingface.co/bartowski/ukisai_Swift-Qwen4-35B-A3B-GGUF), unsloth, mradermacher
  (unverified, from memory).
- Evidence: "Imatrix definitely helps reduce KLD & PPL, at the cost of 5-10% slower inference";
  measured tg128 about 85 t/s for iq3_xxs/iq2_* versus about 90 t/s for q3_k/q4_k
  (https://unsloth.ai/docs/models/qwen3.5/gguf-benchmarks). In the table above bartowski IQ4_XS
  (17.42 GB, mean KLD 0.0234) is close to Q4_K_M quality (0.0182) at 2.3 GB less.
- bartowski's guidance: "if you're aiming for below Q4, and you're running cuBLAS (Nvidia) ...
  you should look towards the I-quants"; on CPU they "will be slower than their K-quant
  equivalent" (same card). This matters here when layers or experts run on the 9700X.
- Compatibility: same as K-quants.

### B.3 Publisher "dynamic" quants

- Unsloth Dynamic: current is Dynamic v3.1 (Nov 2026), files named `UD-*` (e.g. `UD-Q4_K_XL`,
  `UD-IQ3_XXS`). Per-tensor bit allocation chosen per model plus a chat/agentic calibration set;
  pure post-training ("we do NOT use QAT or QAD"). Dynamic 2.0 is labelled "(Old)"
  (https://unsloth.ai/docs/basics/dynamic-3.0-ggufs). Vendor claims: ">10% top-1 better accuracy
  at the same size compared to every other provider" on Qwen3.8-27B; mostly at the low-bit end
  ("the bigger ones not so much, so we still use our old UD-2 for the larger quants").
- Qwen4-35B-A3B, Unsloth's measurements (released 2026-12-04; mean KLD over 11 eval sets;
  accuracy = GSM8K + MATH-500 + CRUXEval-O + MMLU-Pro, BF16 = 95.3%; "RAM" = weights with the
  engram table left on SSD) (https://unsloth.ai/docs/models/qwen4):

  | Quant | RAM+VRAM weights | Mean KLD | Top-1 agreement | Accuracy | BFCL v3 tool calling |
  |---|---|---|---|---|---|
  | UD-Q8_K_XL | 40.5 GB | 0.0171 | 95.49% | 94.8% | 0.870 (ref) |
  | UD-Q6_K_XL | 30.5 GB | 0.0247 | 94.52% | 94.9% | not listed |
  | UD-Q4_K_XL | 24.7 GB | 0.0375 | 93.20% | 95.0% | 0.863 |
  | UD-IQ4_XS | 20.5 GB | 0.0532 | 91.83% | 95.2% | 0.868 |
  | UD-Q3_K_XL | 19.4 GB | 0.0569 | 91.39% | 94.0% | 0.868 |
  | UD-IQ3_XXS | 17.2 GB | 0.0760 | 89.96% | 94.8% | 0.868 |
  | UD-Q2_K_XL | 16.2 GB | 0.0928 | 88.98% | 94.8% | 0.873 |
  | UD-IQ2_M | 15.1 GB | 0.1084 | 88.00% | 94.3% | 0.868 |
  | UD-IQ1_S | 9.8 GB | 0.3008 | 80.10% | 89.6% | 0.818 (-5.2, CI [-9.2, -1.8]) |

  Reading: short-answer benchmarks and single-call BFCL barely move until 1-bit, while
  distribution agreement (KLD, top-1) degrades steadily. See B.7 for why agents feel the latter.
- bartowski per-tensor layouts (new): "Some of these files were built with a layout computed for
  this model instead of llama.cpp's standard one-size-fits-all rules." Measured on the same
  architecture: "Q4_K_M reached 0.68x, Q3_K_M 0.26x and IQ1_M 0.82x the KL divergence of the
  standard layout at the same file size" (KLD 0.0598 vs 0.0852 at Q4_K_M; 0.1303 vs 0.6185 at
  Q3_K_M). Naming changed: `_L` now means the larger size of the base type, not "Q8 embeddings"
  (https://huggingface.co/bartowski/ukisai_Swift-Qwen4-35B-A3B-GGUF).
- Compatibility: ordinary GGUF; runs anywhere llama.cpp runs if the build is new enough.

### B.4 QAT releases (Google Gemma 4 QAT)

- What: the model is fine-tuned while simulating 4-bit weights, so the 4-bit file is the trained
  target. Google's Gemma 4 QAT launched 2026-06-05
  (https://blog.google/innovation-and-ai/technology/developers-tools/quantization-aware-training-gemma-4/).
- Who/what files: `google/gemma-4-{E2B,E4B,12B,26B-A4B,31B}-it-qat-q4_0-gguf`, `-qat-q4_0-unquantized`,
  `-qat-w4a16-ct` (compressed-tensors "for native, optimized inference with vLLM"), and mobile
  variants (https://huggingface.co/google/gemma-4-26B-A4B-it-qat-q4_0-gguf). Unsloth re-converts
  them as a single `UD-Q4_K_XL` per model (https://unsloth.ai/docs/models/gemma-4/qat).
- Sizes (Unsloth QAT GGUFs): 12B 6.72 GB, 26B-A4B 14.2 GB, 31B 17.3 GB, about 72% smaller than BF16 (same page).
- Evidence:
  - Google: QAT "allows preserving similar quality to bfloat16" (model card); the blog gives no
    benchmark deltas ("even higher overall quality compared to standard PTQ baselines").
  - Gemma 3 (previous generation), Unsloth's MMLU harness: 12B QAT Q4_0 67.07% vs 67.15% BF16;
    27B 70.64% vs 71.5% (https://unsloth.ai/docs/basics/dynamic-3.0-ggufs).
  - Conversion matters. Unsloth: "naively converting the QAT Q4_0 checkpoint to Q4_0 in llama.cpp
    land actually degraded accuracy". Top-1 agreement with the BF16 QAT model, Unsloth conversion
    vs naive Q4_0: 12B 88.76% vs 74.08%; 26B-A4B 85.63% vs 70.20%; 31B 96.67% vs 87.91%
    (https://unsloth.ai/docs/models/gemma-4/qat). Whether Google's official GGUF matches the
    "naive" numbers: could not verify.
  - Do not requantize QAT files upward: "precisions higher than the uploaded UD-Q4_K_XL version
    degrade accuracy rather than improve it" (same page).
- Compatibility: GGUF in llama.cpp/Ollama/LM Studio (named in Google's blog); w4a16-ct only in vLLM.

### B.5 EXL3

- What: "a streamlined variant of QTIP" with on-the-fly Hessians; any target bitrate, e.g.
  2.17 / 2.65 / 3.17 / 3.65 / 4.17 / 5.13 / 6.08 bpw for Qwen4-35B-A3B
  (https://github.com/turboderp-org/exllamav3, https://huggingface.co/turboderp/Qwen4-35B-A3B-exl3).
- Who: turboderp, ArtusDev, MikeRoz, MetaphoricalCode, ReadyArt, isogen (README).
- Evidence: KLD-vs-VRAM and PPL-vs-VRAM comparisons are published as chart images only on the
  README and model cards; no numeric table in text. Could not extract numbers. Unsloth claims
  its Dynamic v3.1 Qwen3.8-27B quants surpass "Exllama-3 and GSQ-RCO" on the Pareto frontier
  (vendor claim, also a chart: https://unsloth.ai/docs/basics/dynamic-3.0-ggufs). Net: the
  long-standing "EXL beats GGUF per bit" assumption is now contested; could not verify either way.
- Compatibility: ExLlamaV3 only (TabbyAPI; Unsloth's optional ExLlamaV3 engine).

### B.6 AWQ

- What: activation-aware 4-bit weight quantization for GPU serving stacks (description
  unverified, from memory).
- Status: "The AutoAWQ library is deprecated"; the function "has been adopted by the vLLM
  project in llm-compressor". Loaded in vLLM with `--quantization auto_awq`
  (https://docs.vllm.ai/en/latest/features/quantization/auto_awq/).
- Evidence: quality numbers from a primary source: could not verify in this timebox.
- Compatibility: vLLM / Transformers, i.e. Linux. Not usable by llama.cpp or Ollama. Irrelevant
  on this PC unless WSL is added.

### B.7 Conclusions for 16 GB VRAM

Budget: 15.3 GB free minus about 1 GB safety margin (llama.cpp `--fit-target` default) minus
KV cache (section C.1) minus compute buffers leaves roughly 12-13.5 GB for weights at 16-32K context.

1. Dense models up to about 14B: take Q5_K_M or Q6_K (or the QAT 4-bit build when one exists,
   e.g. Gemma 4 12B QAT at 6.72 GB). Evidence shows Q5/Q6/Q8 indistinguishable from BF16 on task
   scores; Q8_0 buys nothing measurable for its size.
2. Dense 24-32B: nothing at 4 bits fits (27B IQ4_XS is 15.0 GB, see C.4; Gemma 4 31B QAT is 17.3 GB).
   Either accept about 3 bpw fully in VRAM (27B IQ3_XXS 11.3-11.5 GB at up to 32K context) or
   pick a different model. Do not run a 4-bit dense 27B partially offloaded: section C.4 shows
   it is slower than the 3-bit one and far slower than a MoE.
3. MoE 26-35B with about 3-4B active (Qwen4-35B-A3B, Gemma 4 26B-A4B): this is the sweet spot
   for 16 GB + 32 GB RAM. Take a 4-bit dynamic/imatrix file (UD-Q4_K_XL, UD-IQ4_XS, Q4_K_M) and
   keep the experts that do not fit in system RAM (section C.5). Unsloth's own advice for 16 GB
   is one step lower ("For 16GB, RTX 5080 - UD-Q3_K_XL"). With about 21 GB RAM free, UD-Q4_K_XL
   (24.7 GB resident, of which 21.6 GB is listed as "MoE total size", read here as the expert
   weights) fits only if several GB of experts sit in VRAM;
   UD-IQ4_XS (20.5 GB) or UD-Q3_K_XL (19.4 GB) leave more headroom. Measure before committing.
4. At 4 bits and below prefer imatrix or dynamic files over plain ones (KLD 0.68x at Q4_K_M,
   0.26x at Q3_K_M for computed layouts; B.3). At Q5 and above the publisher matters little.
5. Source GGUFs from Hugging Face (unsloth, bartowski) rather than relying on Ollama library tags
   when the exact quant matters; Ollama imports GGUF without requantizing.

What is concretely lost below 4 bits per weight:

- Agreement with the full model drops faster than benchmark scores. Qwen4-35B-A3B top-1
  agreement: 93.2% (Q4_K_XL), 91.4% (Q3_K_XL), 88.0% (IQ2_M), 80.1% (IQ1_S); mean KLD 0.0375,
  0.0569, 0.1084, 0.3008 (B.3).
- Multi-token trajectories diverge. Unsloth's "Divergence-300 @32" (greedy 32-token match to
  BF16 on held-out agentic prompts): "a sharp drop off from UD-Q2_K_XL to UD-IQ2_S ... from
  around 25% accuracy to under 8-10%. This sharp drop off means tool calling and non thinking
  modes break down" (https://unsloth.ai/docs/basics/dynamic-3.0-ggufs).
- Failure modes named by the publisher for very low bits: "Excessive looping", "Empty responses",
  and "the model will either fail to call tools, keep calling tools or not even call them"; "only
  general knowledge is retained when quantized heavily" (same page). Mitigations they apply:
  `presence_penalty 1.5`, `min_p 0.01` (https://unsloth.ai/docs/models/qwen4).
- Knowledge/reasoning scores: Gemma 3 27B MMLU 71.2 (Q4_K_M), 70.7 (Q3_K_M), 68.5 (Q2_K),
  59.2 (IQ2_XXS), 48.1 (IQ1_M) (B.1). Rule of thumb from these three datasets: 3 bits costs
  about 0.5-1.5 points and noticeably more drift; 2 bits costs 3+ points and unreliable agents.
- Standard-recipe 3-bit files can be much worse than the number suggests on new architectures:
  standard-layout Q3_K_M KLD 0.6185 vs 0.0852 for Q4_K_M, a 7x jump (B.3).
- Long-context retrieval held up in one test: Qwen4 UD-Q3_K_XL and above score 1.000 on a
  RULER-style set at 32K-128K; only UD-IQ1_S is clearly lower (https://unsloth.ai/docs/models/qwen4).
- Speed does not improve: all quants decode at about the same tokens/s when fully on GPU
  (152-172 t/s across UD-IQ1_S to UD-Q8_K_XL on a B200; same page), and I-quants are 5-10%
  slower. The only speed reason to go below 4 bits is to stop spilling out of VRAM.

---

## C. Runtime levers

### C.1 Context length versus KV-cache memory

Source of truth: llama.cpp allocates, per layer that has attention state, one K tensor of
`n_embd_k_gqa x kv_size` and one V tensor of `n_embd_v_gqa x kv_size` in types `type_k`/`type_v`
(https://github.com/ggml-org/llama.cpp/blob/master/src/llama-kv-cache.cpp, tensor creation near
`ggml_new_tensor_3d(ctx, type_k, n_embd_k_gqa, kv_size, n_stream)`).

Formula (upper bound for ordinary full-attention layers):

```
KV bytes = n_ctx x n_attn_layers x 2 x (head_dim x n_kv_heads) x bytes_per_value
bytes_per_value: f16 = 2.0, q8_0 = 1.0625 (8.5 bits), q4_0 = 0.5625 (4.5 bits)
```

`head_dim` and `n_kv_heads` come from GGUF metadata / `config.json` (`head_dim`,
`num_key_value_heads`); `n_ctx` is the total across slots (use one slot; in Ollama "parallel
request processing ... results in increasing the context size by the number of parallel
requests", https://docs.ollama.com/faq, default parallel is 1).

Worked examples (arithmetic is mine from published configs; architecture assumptions flagged):

| Model (config source) | Attention layers | head_dim x kv_heads | Per token f16 | 32K | 64K | 128K |
|---|---|---|---|---|---|---|
| Qwen3-14B, dense (https://huggingface.co/unsloth/Qwen3-14B) | 40 | 128 x 8 = 1024 | 160 KiB | 5.0 GiB | 10.0 GiB (above its 40,960 limit) | n/a |
| Qwen3.8-27B (https://huggingface.co/unsloth/Qwen3.8-27B) | 16 of 64, assuming `full_attention_interval: 4` means 1 in 4 | 256 x 4 = 1024 | 64 KiB | 2.0 GiB | 4.0 GiB | 8.0 GiB |
| Qwen4-35B-A3B (https://huggingface.co/unsloth/Qwen4-35B-A3B) | 10 of 40, same assumption | 256 x 2 = 512 | 20 KiB | 0.63 GiB | 1.25 GiB | 2.5 GiB |

Example calculation, Qwen3-14B at 32,768 tokens, f16: 32768 x 40 x 2 x 1024 x 2 = 5.37e9 bytes
= 5.0 GiB; with q8_0 K and V: x 0.53 = 2.66 GiB; with q4_0: x 0.28 = 1.41 GiB.

Caveats:
- Hybrid models break the simple layer count. The Qwen3.5+/Qwen4 rows are estimates and are
  unverified against a real load; linear-attention layers keep a small fixed recurrent state
  instead. A rough cross-check: a third-party run of Qwen3.5-27B IQ3_XXS grew 12.8 to 13.5 GB
  VRAM going from 19K to 32K context (about 54 KB per token, against 64 KiB predicted)
  (https://glukhov.org/llm-performance/benchmarks/best-llm-on-16gb-vram-gpu/).
- Sliding-window models (Gemma 4: `sliding_window: 1024`) store only the window for local layers
  unless `--swa-full` is set. Unsloth: "llama.cpp's default 256K context for 26B A4B adds ~5 GB
  of KV cache" (https://unsloth.ai/docs/models/gemma-4/qat), far below the all-global bound.
- So: use the formula as an upper-bound estimator, then read the real number from the runtime:
  llama-server logs `llama_kv_cache: size = ... MiB ... K (f16): ... V (f16): ...`, and the router
  reports `memory.{min,max,effective}.devices[].context` in bytes from `GET /models` (server README).
- Defaults: llama-server `-c 0` loads the model's trained context, then `--fit` shrinks it to
  what fits (floor `--fit-ctx` 4096). Ollama defaults to 4k on this card (A.1).
- Prompt-cache extras in llama-server also use host RAM: `--cache-ram` default 8192 MiB and
  `--ctx-checkpoints` default 32 per slot (server README). With 21 GB free RAM and MoE experts in
  RAM, consider lowering `--cache-ram`.

### C.2 KV-cache quantization

- Memory: q8_0 "approximately 1/2 the memory of f16", q4_0 "approximately 1/4" (https://docs.ollama.com/faq).
  Exact: 8.5 and 4.5 bits per value versus 16.
- Quality (Ollama docs): q8_0 "very small loss in precision, this usually has no noticeable
  impact ... (recommended if not using f16)"; q4_0 "small-medium loss in precision that may be
  more noticeable at higher context sizes". "Models that have a high GQA count (e.g. Qwen2) may
  see a larger impact."
- Quality (numbers, llama.cpp draft PR #7412, May 2024, f16 weights, baseline PPL 6.2322; the
  feature itself landed via PR #7527) (https://github.com/ggml-org/llama.cpp/pull/7412):

  | K / V type | Bits per value | Delta PPL |
  |---|---|---|
  | f16 / f16 | 16 | +0.0024 |
  | q8_0 / q8_0 | 8.5 | +0.0046 |
  | q8_0 / q4_0 | 6.5 | +0.0244 |
  | q4_0 / q4_0 | 4.5 | +0.2087 |
  | (reference: q4_0 weights, f16 cache) | | +0.4649 |

  "The K cache seems to be much more sensitive to quantization than the V cache." Practical
  reading: q8_0/q8_0 is free; K=q8_0 with V=q4_0 is the next step; avoid K=q4_0. These are old
  single-model numbers; current llama.cpp adds rotations for quantized KV (source comment in
  `llama-context.cpp`), effect not quantified: could not verify. No tool-calling-specific
  measurement found.
- Ollama: set `OLLAMA_KV_CACHE_TYPE=q8_0` (or `q4_0`, default `f16`) in the server environment.
  "Currently this is a global option". It applies "when Flash Attention is enabled"
  (https://docs.ollama.com/faq). On Windows set it as a user environment variable, then quit the
  tray app and relaunch (https://docs.ollama.com/windows).
- llama.cpp: `-ctk TYPE` / `-ctv TYPE` (`--cache-type-k`, `--cache-type-v`; env
  `LLAMA_ARG_CACHE_TYPE_K/V`), allowed: f32, f16, bf16, f8_e4m3, q8_0, q4_0, q4_1, iq4_nl, q5_0,
  q5_1; default f16; per model, so settable in a router preset (server README). Requires flash
  attention for the V cache: the context constructor throws "quantized V cache was requested,
  but this requires Flash Attention" (https://github.com/ggml-org/llama.cpp/blob/master/src/llama-context.cpp).
  K and V types must match for MLA/DeepSeek-4 architectures (same file).
- LM Studio: KV quantization load option "requires Flash Attention to be enabled"
  (https://lmstudio.ai/llms.txt). TabbyAPI: `cache_mode` as `k_bits,v_bits` from 2-8, or
  FP16/Q8/Q6/Q4 (https://github.com/theroyallab/tabbyAPI/blob/main/config_sample.yml).

### C.3 Flash attention

- llama.cpp: `-fa, --flash-attn [on|off|auto]`, default `auto` (server README).
- Ollama: "uses Flash Attention automatically when the selected backend and devices support it";
  force with `OLLAMA_FLASH_ATTENTION=1`, disable with `=0`. It "can significantly reduce memory
  usage as the context size grows" (https://docs.ollama.com/faq). No numbers given by either source.
- Action: leave on auto; verify from the load log that it resolved to on, because KV quantization
  silently depends on it in Ollama and hard-fails without it in llama.cpp.

### C.4 Partial GPU offload and the speed cliff

- Controls: llama.cpp `-ngl N|auto|all` (default auto) with `--fit` choosing layers and context to
  leave `--fit-target` MiB free (server README). Ollama decides automatically and reports the
  split in `ollama ps` (`PROCESSOR` column, e.g. "48%/52% CPU/GPU"); its docs say "avoid
  offloading the model to CPU" (https://docs.ollama.com/context-length, https://docs.ollama.com/faq).
- Measured cliff on a 16 GB card (RTX 4080, i7-14700, 64 GB RAM, Linux, llama.cpp; third-party,
  undated 2026, generation tokens/s at 19K / 32K / 64K context)
  (https://glukhov.org/llm-performance/benchmarks/best-llm-on-16gb-vram-gpu/):

  | Model, quant (file GB) | 19K | 32K | 64K | Note |
  |---|---|---|---|---|
  | Qwen3.5-27B IQ3_XXS (11.3) dense | 44.9 | 44.9 | 23.6 | fits until 64K, then halves |
  | Qwen3.5-27B IQ4_XS (15.0) dense | 20.5 | 17.4 | 13.3 | never fits |
  | gemma-4-31B UD-IQ3_XXS (11.8) dense | 29.2 | 18.4 | 8.1 | |
  | Qwen3.6-35B-A3B UD-IQ3_XXS (13.2) MoE | 147.5 | 149.1 | 145.8 | fits |
  | Qwen3.6-35B-A3B UD-IQ4_XS (17.7) MoE | 95.0 | 92.3 | 86.4 | spills, still fast |
  | gemma-4-26B-A4B UD-IQ4_XS (13.4) MoE | 121.7 | 114.9 | 96.1 | |

  Reading: a dense model loses about half its speed as soon as a few layers leave VRAM and keeps
  falling (45 to 24 to 13 t/s); a small-active-parameter MoE loses about a third (147 to 90 t/s).
  Same source: Qwen3.5-27B IQ4_XS with 65 layers on GPU at 18K gave 38.0 t/s, with 53 layers at
  64K gave 15.7 t/s. Expect lower absolute numbers on an RTX 5060 Ti (slower GPU than a 4080;
  no 5060 Ti measurements found: could not verify).
- Old official illustration of the same effect: 30B q4_0, CPU only 1.7 t/s vs fully offloaded
  8.7-9.1 t/s (https://github.com/ggml-org/llama.cpp/blob/master/docs/development/token_generation_performance_tips.md).
- Threads when anything runs on CPU: use physical cores (8 here); oversubscription slows
  generation (same doc).
- Windows-specific: the NVIDIA driver can silently spill VRAM into shared system memory instead
  of failing, which looks like a sudden slowdown (unverified, from memory; the driver's "CUDA
  Sysmem Fallback Policy" setting controls it). The app should detect near-full VRAM itself.

### C.5 Keeping MoE experts in system RAM

- Current llama.cpp flags (server README; implementation in `common/arg.cpp` and `common/common.h`):
  - `-cmoe, --cpu-moe`: "keep all Mixture of Experts (MoE) weights in the CPU" (env `LLAMA_ARG_CPU_MOE`).
  - `-ncmoe, --n-cpu-moe N`: "keep the MoE weights of the first N layers in the CPU" (env
    `LLAMA_ARG_N_CPU_MOE`). Source confirms it adds overrides for blocks 0..N-1; a January 2026
    guide claiming it counts from the highest-numbered layers is contradicted by current source
    (https://huggingface.co/blog/Doctor-Shotgun/llamacpp-moe-offload-guide).
  - Both are sugar for `-ot, --override-tensor "<regex>=CPU"` with the regex
    `\.ffn_(up|down|gate|gate_up)_(ch|)exps`. Manual form still works: `-ot "exps=CPU"`.
  - `--moe-cache-mib N`: "GPU cache size in MiB for the MoE experts kept in the CPU" (default 0,
    off; env `LLAMA_ARG_MOE_CACHE_MIB`), plus `--moe-cache-cpu-share F`. Added by PR #29887,
    merged 2026-10-07: an LRU cache of hot experts on the GPU, used for batches of 32 tokens or
    fewer; author suggests about 10% of total expert size; `--fit` accounts for it; single-device
    (https://github.com/ggml-org/llama.cpp/pull/29887).
  - Draft-model equivalents: `--cpu-moe-draft`, `--n-cpu-moe-draft`.
  - Related, for Qwen4 only: the 11.5-21.8 GB n-gram "engram" table is read from SSD on demand with
    `--load-mode mmap --lazy-mode on -ot per_layer_token_embd=CPU` (`--lazy-mode` default `auto`
    already does this for tensors over 4 GiB) (https://unsloth.ai/docs/models/qwen4, server README).
- Mechanism: attention, norms, router and shared parts stay in VRAM (`-ngl all`); only the large
  per-expert FFN matrices live in RAM. Per token only the routed experts (8 of 256 in Qwen4) are
  touched, so CPU work is small; the cache moves the hottest ones back to the GPU.
- Tuning procedure for this PC: `-ngl all`, start at `--cpu-moe`, then lower N in `--n-cpu-moe N`
  until VRAM is about 1 GB short of full at the target context; add `--moe-cache-mib` with what is
  left. Use `--fit off` while tuning so out-of-memory is explicit (procedure from the HF guide above).
- Ollama: no equivalent. Feature request "use cpu to offload moe weights to reduce the VRAM
  usage" is open since 2025-08-07 with no maintainer answer. One user reports that setting
  `LLAMA_ARG_CPU_MOE=1` (plus `GGML_CUDA_NO_PINNED=1`) in the Ollama server environment with
  `num_gpu 99` worked on 0.30.0 on Windows; it is undocumented and applies to every model
  (https://github.com/ollama/ollama/issues/11772). Treat as unsupported.
- LM Studio: "Force Model Expert Weights onto CPU" load setting (A.3). TabbyAPI/ExLlamaV3:
  `cpu_moe_offload_layers`, `cpu_moe_split_experts` (per-layer split with "dynamic placement
  keeping hot experts in VRAM"), `cpu_moe_threads`, `cpu_moe_pinned_arena`
  (https://github.com/theroyallab/tabbyAPI/blob/main/config_sample.yml). Unsloth applies offload
  and the cache automatically (https://unsloth.ai/docs/models/qwen4).
- Reported tokens/s, MoE around 30-35B with 3B active:

  | Source | Setup | Result |
  |---|---|---|
  | Unsloth (vendor; GPU model and quant not stated) https://unsloth.ai/docs/models/qwen4 | Qwen4-35B-A3B not fitting in VRAM, 16 GB | 70 t/s normal, 127 t/s with `--moe-cache-mib` |
  | same | 24 GB / 8 GB | 69-72 to 131-138 / 53 to 95 |
  | glukhov (third-party) | Qwen3.6-35B-A3B UD-IQ4_XS 17.7 GB, RTX 4080 16 GB, 19K-64K ctx | 95.0 / 92.3 / 86.4 t/s (147 t/s when a 13.2 GB quant fits fully) |
  | PR #30059 author (open PR, different cache design) https://github.com/ggml-org/llama.cpp/pull/30059 | Qwen3.6-35B-A3B IQ2_M, RTX 3070 Laptop 8 GB | 35.0 to 82.2 t/s |
  | PR #29887 author | Qwen3.8-Flash-Next Q4_0 (93.7 GiB), RTX 5090 | 30.8 to 67.8 t/s with `-cmoe --moe-cache-mib 19000` |
  | Reddit via aggregator, low confidence https://aiweekly.co/alerts/qwen3-moe-cpu-expert-offload-doubles-decode-speed-on-12gb-vram | Qwen3-30B-A3B, 12 GB | 17 to 34 t/s by raising `--n-cpu-moe` 8 to 30 |

  No measurement on an RTX 5060 Ti 16 GB + 9700X found: could not verify. Planning range from the
  above: 60-120 t/s for a 4-bit 35B-A3B with experts in RAM and the cache on.

### C.6 Speculative decoding and draft models

- llama.cpp flags were renamed; old `--draft-max/--draft-min` "has been removed" (server README).
  Current: `--spec-type` (none, draft-simple, draft-eagle3, draft-mtp, draft-dflash, draft-dspark,
  draft-dflash2, draft-lilicorr, ngram-simple, ngram-map-k, ngram-map-k4v, ngram-mod, ngram-cache),
  `--spec-draft-model` / `-md`, `--spec-draft-n-max` (default 3), `--spec-draft-n-min` (0),
  `--spec-draft-p-min`, `--spec-draft-ngl` / `-ngld`, `--spec-default`. Types can be mixed
  (https://github.com/ggml-org/llama.cpp/blob/master/docs/speculative.md).
- Embedded MTP heads (no separate file): Qwen4 GGUFs include one; run with
  `--spec-type draft-mtp --spec-draft-n-max 2`. Vendor numbers: "MTP to allow 1.3x faster
  decoding"; RTX 5090 UD-Q4_K_XL 174.9 to 224.0 t/s on code (1.28x), 168.6 to 205.3 on prose
  (1.22x) at n-max 1; depth 3 on prose only 1.04x; acceptance about 0.89 / 0.68 / 0.48-0.51 at
  n-max 1 / 2 / 3; head costs 0.49-0.59 GB at 3-4 bit quants (https://unsloth.ai/docs/models/qwen4).
  These are full-GPU numbers; gain with experts in RAM: could not verify.
- n-gram types need no extra model or VRAM and help when output repeats input (code edits,
  tool-result echo): `--spec-type ngram-mod --spec-ngram-mod-n-match 24 --spec-ngram-mod-n-min 48
  --spec-ngram-mod-n-max 64` (speculative.md). No speedup numbers in the doc.
- A separate draft model costs VRAM that this card needs for context; prefer MTP or n-gram.
- Ollama: Modelfile `PARAMETER draft_num_predict N`: "Separate draft models default to 4;
  embedded MTP tensors require setting this parameter. Set to 0 to disable"
  (https://docs.ollama.com/modelfile). LM Studio: "Draft Model" selector in the Speculative
  Decoding section (https://lmstudio.ai/llms.txt). TabbyAPI: `draft_model` block (config_sample.yml).

### C.7 Keep-alive and unloading

- Ollama (https://docs.ollama.com/faq):
  - "By default models are kept in memory for 5 minutes before being unloaded."
  - Per request `keep_alive`: duration string ("10m"), seconds, negative = keep forever, `0` =
    unload right after the response. Server default `OLLAMA_KEEP_ALIVE`; the request value overrides it.
  - Preload with an empty request; unload with `ollama stop <model>` or
    `POST /api/generate {"model": "...", "keep_alive": 0}`. Inspect with `ollama ps` / `GET /api/ps`.
  - `OLLAMA_MAX_LOADED_MODELS` default "3 * the number of GPUs"; a new model that does not fit
    queues until idle models are unloaded. Set it to 1 for a one-model-at-a-time app.
  - Changing `num_ctx` between requests forces a reload (unverified, from memory).
- llama-server (server README):
  - Single-model mode never unloads by default. `--sleep-idle-seconds N` (default -1, disabled):
    after N idle seconds "the model and its associated memory (including the KV cache) are
    unloaded"; the next task reloads it. `GET /health`, `/props`, `/models`, `/metrics` do not
    wake it or reset the timer; sleeping state is visible in `GET /props`.
  - Router mode: explicit `POST /models/load` and `/models/unload` (`?wait=1` to block until the
    process is gone), LRU eviction at `--models-max` (default 4; set 1 here), optional
    `--models-memory-margin`, per-preset `load-on-startup` and `stop-timeout` (default 10 s
    before forced termination). "A model that is serving requests is never unloaded."
  - Prompt cache persists across requests in a slot (`--cache-prompt` default on); slots can be
    saved/restored to disk via `/slots/{id}?action=save|restore` with `--slot-save-path`.
- LM Studio: JIT-loaded models get a 60 minute TTL by default, per-request `ttl` seconds,
  `lms load --ttl`, Auto-Evict on by default (A.3).

---

## D. Could not verify / open items

- Any tokens/s measurement on an RTX 5060 Ti 16 GB (all 16 GB numbers are RTX 4080 or unnamed).
- An independent cross-runtime tool-calling reliability comparison; all reliability statements
  above are each project's own docs, vendor claims or single issues.
- EXL3 quality numbers in text form (charts only); AWQ quality numbers.
- Whether Google's official Gemma 4 QAT GGUFs carry the accuracy loss Unsloth attributes to
  "naive" Q4_0 conversion.
- KV-cache quantization quality on current models and on tool-calling tasks (only 2024 PPL data).
- KV-cache sizes for hybrid models (Qwen3.8/Qwen4) are computed estimates, not measured loads.
- Ollama: official status of `num_gpu`; `LLAMA_ARG_*` passthrough is a user report only.
- LM Studio 0.4.x: current name/behaviour of the MoE expert setting; bundled llama.cpp build.
- Which llama.cpp Windows CUDA zip is right for RTX 50 (12.4 vs 13.5) is from memory.
- "Strata" GGUF engine in Unsloth: named in the changelog only; nothing else checked.
