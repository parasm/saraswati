# Landscape: runtimes, quantization, levers and models for this PC

Written 2026-12-13 by synthesising three research files, with no new research:
[runtimes-quant-levers.md](research/runtimes-quant-levers.md), [models.md](research/models.md) and
sections 1 to 3 of [toolchain.md](research/toolchain.md). They hold the full source list; this
document keeps only the URLs most worth checking. Three labels are carried over unchanged: "could
not verify" (no primary source found in the timebox), "unverified, from memory" (recalled, not
fetched) and "vendor claim" (the publisher measured its own product).

The machine, as measured: Windows 10 Pro 22H2 (no Linux, no WSL distro, no Docker), Ryzen 7 9700X
(8 cores, 16 threads, AVX-512), 31.1 GiB DDR5 at 4800 MT/s (a 6000 kit with its memory profile
off) with 18 to 21 GiB available, and an RTX 5060 Ti with 16,311 MiB of VRAM, of which 15,181 to
15,289 MiB is free with the desktop running. After 10 to 15 percent headroom about 13 GiB (14 GB
decimal) of VRAM is usable. One user, one model loaded at a time. File sizes below are decimal GB.
The research files write free VRAM as "15.3 GB" (MiB divided by 1000) and test fits against "13.0
to 13.7 GB", so their fit verdicts are slightly cautious against this budget.

## 1. Verdict

This PC runs current open models well as long as a model's weights and its KV cache (the
per-token attention state that grows with context length) stay inside about 13 GiB of VRAM.
Inside that budget a 9B to 12B model at 4 bits per weight fits with 32k to 128k tokens of context,
and a 27B model fits only in a 2 to 3 bit form. Outside it, a dense model loses about half its
speed as soon as a few layers leave the GPU, while a mixture-of-experts model with about 3B active
parameters loses about a third. Saraswati therefore uses two runtimes that are both built on
llama.cpp: Ollama first, for everyday models and model management, and `llama-server` second, for
the controls Ollama does not expose. vLLM cannot run on this Windows install, Unsloth Studio is
not used, and LM Studio or TabbyAPI can be attached later through a generic OpenAI-compatible
adapter. The working quantization is 4-bit GGUF: the measurements found put 4-bit within about 0.6
points of full precision on a knowledge benchmark, with a measurable drop at 3 bits and unreliable
tool calling at about 2 bits unless the model was trained for low precision. The five models
picked are Qwen3.5-4B, Qwen3.5-9B, Gemma 4 12B (QAT), Bonsai 2 27B, and Qwen3.6-35B-A3B with its
experts in system RAM. Two things stay open until Saraswati measures them itself: no speed figure for
an RTX 5060 Ti was found, and both daily-driver families have open tool-calling bugs in Ollama
with no independent benchmark to rank them.

## 2. Runtimes

A runtime is the program that loads model weights and serves completions over a local HTTP API.
The decisions:

1. **Ollama is the primary runtime** for everyday models. Its model library, pull with progress,
   loaded-model state and one-command install fit Saraswati's model management and its acceptance
   checks. Context length is always set explicitly per model, because Ollama defaults to 4k on any
   card under 24 GiB.
2. **llama.cpp `llama-server` is the second provider**, used where Ollama lacks a lever: MoE
   experts in system RAM (`--cpu-moe`, `--n-cpu-moe`), a per-model KV-cache type, and Hugging Face
   GGUFs with separate vision files. It also supplies the Lab's GGUF conversion and quantization
   tools.
3. **Any OpenAI-compatible URL is the third adapter**, which is how LM Studio or TabbyAPI could be
   attached later. **vLLM and Unsloth Studio are not used.**

| Runtime | Best at | Windows | Version found | Licence | Saraswati |
|---|---|---|---|---|---|
| Ollama | Zero-config install, curated library, pull and run, `keep_alive` lifecycle | Native, per-user, no admin | v0.40.22 (2026-12-05) | MIT | Primary |
| llama.cpp `llama-server` | Every lever as a per-model flag, newest architectures first, router mode | Native prebuilt CUDA zips | v1.1.1 (2026-12-04); nightly b13171 (2026-12-11) | MIT | Second provider, Lab tools |
| LM Studio | GUI model management with per-model load settings | Native | 0.4.31 (2026-12-09) | Proprietary | Not bundled; third adapter |
| vLLM | Multi-user batched GPU serving (unverified, from memory) | Not supported, WSL only | v0.35.0 (2026-12-08) | Apache-2.0 | Not used |
| ExLlamaV3 with TabbyAPI | GPU-only EXL3 inference at any bits per weight | Native, needs a Python and PyTorch environment | ExLlamaV3 v1.7.4 (2026-12-13); TabbyAPI rolling | MIT; AGPL-3.0 | Not bundled; third adapter |
| Unsloth Studio | No-code fine-tuning plus the publisher's own GGUFs | Native | v0.1.934-beta (2026-12-12) | Apache-2.0 core, AGPL-3.0 UI | Not used; its GGUFs are |

### 2.1 Ollama

On this PC Ollama is a manager around llama.cpp: releases bump the bundled build explicitly
(b12973 in v0.40.21), so it lags upstream by days to weeks. Releases arrive about twice a week, so
Saraswati pins a version.

- Windows: requires "Windows 10 22H2 or newer" and NVIDIA driver 551.61 or newer, and installs per
  user without admin. A standalone `ollama-windows-amd64.zip` (1.77 GB) exists "for embedding
  Ollama in existing applications" and carries its own CUDA 12 and 13 runtimes. The RTX 5060 Ti is
  on the supported list (https://docs.ollama.com/gpu).
- API: `/api/chat`, `/api/tags`, `/api/show`, `/api/pull` (byte progress, resumable) and `/api/ps`
  (`size_vram`, `context_length`), plus OpenAI-compatible and Anthropic-compatible routes.
- Tool calling: supported with streaming and parallel calls. Reliability depends on Ollama's
  per-model parsers, and fixes still ship in point releases (section 5.2 lists the open issues).
- Gotchas here: the default context is 4k ("< 24 GiB VRAM: 4k context", while agents "should be
  set to at least 64000 tokens", https://docs.ollama.com/context-length); the OpenAI-compatible
  endpoint cannot set context per request; KV-cache type and flash attention are global; there is
  no control for MoE experts; it "does not quantize GGUF models during import"; and `num_gpu`
  (layers on GPU) has left the documented parameters (whether it still works: could not verify).

### 2.2 llama.cpp `llama-server`, including router mode

The reference server for GGUF models, a single native binary. v1.0.0 was announced on 2026-11-13
with a stable C API commitment; the v1.1.1 release points at nightly build b12977 for binaries.

- Windows: prebuilt zips per build. For this PC (the driver reports CUDA 13.5) the choice is
  `llama-<build>-bin-win-cuda-13.5-x64.zip` plus `cudart-llama-bin-win-cuda-13.5-x64.zip` in one
  user folder, with no CUDA Toolkit install. GGUF is the only format it loads.
- Tool calling: OpenAI-style function calling, with the Jinja chat-template engine on by default.
  Templates without a native handler fall back to a "Generic" one that "may consume more tokens
  and be less efficient". Reliability depends on the chat template embedded in the GGUF.
- Router mode: started with no model, it manages several, taken from the Hugging Face cache,
  `--models-dir`, or a `--models-preset` INI file whose per-model keys are the CLI flags (`c`,
  `n-gpu-layers`, `n-cpu-moe`). Requests route on the `"model"` field. `POST /models/load` and
  `/models/unload` control loading, `GET /models` reports status and a per-device memory estimate,
  and `GET /models/sse` streams progress. Each model is a child process, so an unload or crash
  frees its VRAM completely. `--models-max` defaults to 4; here it is 1.
- Port: the default differs between the master README (9931) and older releases (8080) and could
  not be verified at the pinned build, so Saraswati always passes `--host` and `--port`.
- Lab tools: `llama-quantize.exe` and `llama-imatrix.exe` are in the zip. `convert_hf_to_gguf.py`
  is not; it needs a source checkout of the matching tag and its own Python environment, because
  its pins (torch 2.11.0 CPU, transformers 4.57.6) conflict with the fine-tuning environment.

### 2.3 The four that are not bundled

- **LM Studio.** A desktop GUI over llama.cpp with a broad API and a load setting that forces MoE
  expert weights onto the CPU (current 0.4.x wording: could not verify). It is proprietary: the
  terms prohibit "sublicense, distribute, sell" and integration "other than through Company
  published interfaces" (https://lmstudio.ai/terms). An app can talk to it but cannot bundle it.
- **vLLM.** A server for safetensors models (the standard Hugging Face weight format). "vLLM does
  not support Windows natively"; the documented route is WSL, which this PC lacks
  (https://docs.vllm.ai/en/latest/getting_started/installation/gpu/), and its GGUF support is
  "highly experimental and under-optimized".
- **ExLlamaV3 with TabbyAPI.** A GPU inference library for the EXL3 format behind an
  OpenAI-compatible server. Native on Windows, with CPU offload of MoE experts. The costs: a
  multi-GB Python and PyTorch environment instead of one binary, three releases in five days, an
  AGPL-3.0 server that calls itself "a hobby project", and no GGUF.
- **Unsloth Studio.** A beta desktop app for no-code fine-tuning and for running Unsloth's GGUFs,
  "powered by llama.cpp", with near-daily releases and an AGPL-3.0 UI. It is a competing app
  wrapping `llama-server`, so Saraswati does not use it as a runtime, but it does use Unsloth's GGUFs
  and model documentation, the best-documented quant source found.

### 2.4 The research recommended the opposite order

The runtime research recommended `llama-server` in router mode as primary and Ollama as secondary:
every lever in section 4 is a per-model flag settable from a preset file, the router API reports
per-device memory estimates, new architectures land there first, and Ollama is "llama.cpp behind a
wrapper with fewer controls" (4k default context, global KV type, no MoE control).

The lead chose Ollama first for fit with the app rather than breadth of levers. Ollama's library,
pull with progress, loaded-model state and one-command install fit Saraswati's model management and
its acceptance checks, and the first three are documented endpoints (`/api/tags`, `/api/pull`,
`/api/ps`). The research's objections are handled rather than ignored: context is set explicitly
on every model, and every lever Ollama lacks is reached through `llama-server`. The remaining
cost: Ollama's tool-call behaviour depends on its per-model parsers, it trails upstream llama.cpp,
and its KV-cache type cannot differ between models.

## 3. Quantization

Quantization stores each weight in fewer bits than the 16-bit original (BF16), trading accuracy
for size. Bits per weight (bpw) is the average over the file. GGUF is llama.cpp's single-file
model format, the only one both of Saraswati's runtimes load. Two measures appear below: KL
divergence (KLD) is how far the quantized model's next-token probabilities are from the full
model's (lower is better), and top-1 agreement is how often both pick the same next token.

| Format | What it is | Runs in | Use on this PC |
|---|---|---|---|
| GGUF K-quants (Q4_K_M, Q5_K_M, Q6_K, Q8_0) | llama.cpp block quantization mixing bit widths across tensors | Any llama.cpp-based runtime | The default |
| imatrix and I-quants (IQ3_*, IQ4_*) | Calibration-weighted rounding; IQ types are a denser encoding at 4 bits and below | Same | Preferred at 4 bits and below |
| Publisher "dynamic" quants (Unsloth `UD-*`, bartowski computed layouts) | Bit allocation chosen per tensor for each model | Same, if the build is new enough | Used for the MoE pick |
| QAT releases (Gemma 4) | Model trained with 4-bit weights simulated | GGUF: llama.cpp, Ollama, LM Studio | Used for Gemma 4 12B |
| EXL3 | ExLlamaV3's format, any target bpw | ExLlamaV3 only | Not used |
| AWQ | 4-bit format for GPU serving stacks | vLLM, Transformers | Not usable (Linux) |

### 3.1 GGUF K-quants

Standard sizes are about 4.8 bpw for Q4_K_M, 5.7 for Q5_K_M and 6.6 for Q6_K (unverified, from
memory); Q8_0 is 8.5. Gemma 3 27B on 5-shot MMLU (a multiple-choice knowledge benchmark), Unsloth's
own harness, BF16 scores 71.5 (https://unsloth.ai/docs/basics/dynamic-3.0-ggufs):

| Quant | Q8_0 | Q6_K | Q5_K_M | Q4_K_M | Q3_K_M | IQ3_XXS | Q2_K | IQ2_XXS | IQ1_M |
|---|---|---|---|---|---|---|---|---|---|
| MMLU | 71.60 | 71.87 | 71.77 | 71.23 | 70.70 | 68.27 | 68.50 | 59.20 | 48.10 |
| Size, GB | 26.74 | 20.64 | 17.95 | 15.41 | 12.51 | 10.07 | 9.78 | 7.31 | 6.51 |

Q4_K_M to Q8_0 are within about 0.6 points of each other and of BF16. The drop starts at 3 bits
and becomes a cliff below about 2.5. A second dataset (Qwen3.5-35B-A3B, mean KLD against BF16)
has the same shape: 0.0026 at Q8, 0.0069 at Q5, 0.0182 to 0.0192 at Q4_K_M, 0.0324 at Q3_K_M and
0.0970 at Q2, with the warning that such measures "can be misleading as they're highly influenced
by calibration" (https://unsloth.ai/docs/models/qwen3.5/gguf-benchmarks).

### 3.2 imatrix quants and publisher "dynamic" quants

An importance matrix (imatrix) is computed from calibration text and tells the quantizer which
weights matter most, so rounding error lands where it hurts least. bartowski and Unsloth both use
it. "Imatrix definitely helps reduce KLD & PPL, at the cost of 5-10% slower inference." In the
dataset above, bartowski's IQ4_XS is close to Q4_K_M quality (KLD 0.0234 against 0.0182) at 2.3 GB
less. On CPU, I-quants "will be slower than their K-quant equivalent", which matters here whenever
layers or experts run on the 9700X.

Dynamic quants go further and choose the bit width per tensor for each model. Unsloth Dynamic v3.1
(November 2026, files named `UD-*`) is post-training only ("we do NOT use QAT or QAD"); its
headline figure, ">10% top-1 better accuracy at the same size compared to every other provider",
is a vendor claim. bartowski reports a computed layout reaching "0.68x" the KLD of the standard
layout at Q4_K_M and "0.26x" at Q3_K_M at the same file size. Both are ordinary GGUFs.

Unsloth's Qwen4-35B-A3B measurements show what moves as bits fall
(https://unsloth.ai/docs/models/qwen4). From UD-Q4_K_XL to UD-IQ2_M, benchmark accuracy stays at
94.0% to 95.2% (BF16: 95.3%) and the single-call tool score BFCL v3 stays at 0.863 to 0.873, while
top-1 agreement falls from 93.2% to 88.0%. Only UD-IQ1_S breaks visibly (89.6%, 0.818, 80.1%).
Section 3.6 explains why agents feel the agreement loss more than the benchmarks show.

### 3.3 QAT releases

Quantization-aware training (QAT) fine-tunes the model while simulating 4-bit weights, so the
4-bit file is the trained target instead of an approximation made afterwards. Google's Gemma 4 QAT
launched on 2026-06-05 for every Gemma 4 size; Ollama lists `gemma4:12b-it-qat` at 7.2GB.

Google says QAT "allows preserving similar quality to bfloat16" but publishes no benchmark deltas;
on the previous generation, Unsloth measured Gemma 3 12B QAT at 67.07% MMLU against 67.15% for
BF16. Conversion matters: Unsloth reports that naive conversion of the QAT checkpoint "degraded
accuracy" (top-1 agreement of 88.76% for its conversion against 74.08% for the naive one on the
12B, https://unsloth.ai/docs/models/gemma-4/qat). Whether Google's official GGUF matches the naive
numbers: could not verify. The research did not establish which conversion the Ollama `-qat` tag
carries, so Saraswati's benchmark has to judge it.

### 3.4 EXL3 and AWQ

EXL3 is ExLlamaV3's format, produced at any target bitrate. Its quality comparisons are published
as chart images only, and Unsloth claims its dynamic quants now surpass it (vendor claim, also a
chart). The assumption that EXL3 beats GGUF per bit is contested: could not verify either way.
AWQ is activation-aware 4-bit weight quantization for GPU serving stacks (description unverified,
from memory). "The AutoAWQ library is deprecated", its quality numbers could not be verified, and
it does not load in llama.cpp or Ollama, so it is irrelevant on this PC unless WSL is added.

### 3.5 What to choose at 16 GB

The runtime research's conclusions, with how the model picks relate to each:

1. **Dense models up to about 14B:** it says take Q5_K_M or Q6_K, or the QAT 4-bit build where
   one exists; Q8_0 buys nothing measurable for its size. The picks use Q4_K_M for Qwen3.5-4B and
   9B, so here the two research files differ and the picks follow the model research: the Ollama
   library lists the 9B only at Q4_K_M, Q8_0 and BF16 (plus MTP variants), Hugging Face GGUFs of
   Qwen3.5 do not work in Ollama (section 5.1), and the benchmark above puts Q4_K_M within about
   0.6 points of Q8_0. `qwen3.5:9b-q8_0` (10GB) still fits at 32k if Q4 proves too lossy. Gemma 4
   12B uses the QAT build, as advised.
2. **Dense 24B to 32B:** nothing at 4 bits fits (a 27B IQ4_XS is 15.0 GB). Either accept about
   3 bpw fully in VRAM or pick a different model, and do not run a 4-bit dense 27B partly on CPU
   (section 4.4). The pick is Bonsai 2 27B, a ternary (three-valued weights) release derived from
   Qwen3.8-27B at 8.3GB, which leaves more room for context than a 3-bit GGUF (section 5.3).
3. **MoE 26B to 35B with 3B to 4B active:** the research calls this the best match for 16 GB of
   VRAM plus 32 GB of RAM: take a 4-bit dynamic or imatrix file and keep the experts that do not
   fit in system RAM. Unsloth's own advice for 16 GB is one step lower (a 3-bit file, said of
   Qwen4), and the research says to measure before committing. The pick is
   `Qwen3.6-35B-A3B-UD-Q4_K_M.gguf` (22.13 GB).
4. **At 4 bits and below, prefer imatrix or dynamic files.** At Q5 and above the publisher
   matters little. When the exact quant matters, take the GGUF from Hugging Face (Unsloth,
   bartowski) instead of relying on an Ollama library tag.

### 3.6 What is lost below 4-bit

- **Agreement with the full model falls faster than benchmark scores.** Qwen4-35B-A3B top-1
  agreement: 93.2% at Q4, 91.4% at Q3, 88.0% at IQ2_M, 80.1% at IQ1_S.
- **Multi-token paths diverge.** On Unsloth's 32-token greedy-match test there is "a sharp drop off
  from UD-Q2_K_XL to UD-IQ2_S" that "means tool calling and non thinking modes break down." Named
  failure modes: "Excessive looping", "Empty responses", and "the model will either fail to call
  tools, keep calling tools or not even call them".
- **Knowledge scores** fall as in the table in 3.1. The research's rule of thumb: 3 bits costs
  about 0.5 to 1.5 points and noticeably more drift; 2 bits costs 3 or more points and unreliable
  agents.
- **Standard-recipe 3-bit files can be much worse on new architectures:** KLD 0.6185 at Q3_K_M
  against 0.0852 at Q4_K_M in one case, a sevenfold jump.
- **Speed does not improve.** All quants decode at about the same rate when fully on GPU, and
  I-quants are 5 to 10 percent slower. The only speed reason to go below 4 bits is to stop
  spilling out of VRAM.

The one counter-example found is a model built for low precision: Prism ML reports Bonsai 2 27B
(ternary) at 74.92 on BFCL v3 against 76.74 for FP16, 75.05 for UD-Q4_K_XL and 70.28 for a
post-training IQ2_XXS of the same base model. That is a vendor claim
(https://huggingface.co/prism-ml/Ternary-Bonsai-2-27B-gguf).

## 4. Runtime levers

| Lever | Ollama | `llama-server` |
|---|---|---|
| Context length | `OLLAMA_CONTEXT_LENGTH`, per-request `options.num_ctx`, or Modelfile `PARAMETER num_ctx` | `-c N` (preset key `c`) |
| KV-cache type | `OLLAMA_KV_CACHE_TYPE` (f16, q8_0, q4_0), global | `-ctk TYPE`, `-ctv TYPE`, per model |
| Flash attention | Automatic; `OLLAMA_FLASH_ATTENTION=1` or `0` | `-fa` on, off or auto (default auto) |
| Partial GPU offload | Automatic; split shown by `ollama ps` | `-ngl`, `--fit`, `--fit-target` |
| MoE experts in RAM | No supported control | `--cpu-moe`, `--n-cpu-moe N`, `--moe-cache-mib N` |
| Speculative decoding | Modelfile `PARAMETER draft_num_predict N` | `--spec-type`, `--spec-draft-n-max` |
| Keep-alive, unload | `keep_alive`, `OLLAMA_KEEP_ALIVE`, `OLLAMA_MAX_LOADED_MODELS` | `--sleep-idle-seconds`; router load and unload |

Ollama server variables are set per user on Windows and need the server restarted. When Saraswati
starts Ollama as a child process it sets them in the child's environment instead.

### 4.1 Context length against KV-cache memory

The KV cache holds one key tensor and one value tensor per attention layer for every token in the
context, so that earlier tokens are not recomputed. It is the part of VRAM use that grows with
context length. The formula, an upper bound for ordinary full-attention layers, with `head_dim`
and `n_kv_heads` read from the model's GGUF metadata or `config.json`:

```
KV bytes = n_ctx x n_attn_layers x 2 x (head_dim x n_kv_heads) x bytes_per_value
bytes_per_value: f16 = 2.0, q8_0 = 1.0625 (8.5 bits), q4_0 = 0.5625 (4.5 bits)
```

Worked example, Qwen3.5-9B at 32,768 tokens with the default f16 cache. Qwen3.5 is a hybrid: only
8 of its 32 layers are full attention, with 4 KV heads of dimension 256. Per token that is
8 x 2 x (256 x 4) x 2 = 32,768 bytes, and at 32,768 tokens 1.07e9 bytes: 1.07 GB, or 1.0 GiB. For
contrast, Qwen3-14B (dense, previous generation, 40 attention layers) needs
32768 x 40 x 2 x 1024 x 2 = 5.37e9 bytes, or 5.0 GiB, at the same context. The hybrid design is
why the picked models can carry long contexts on this card.

By the same arithmetic the model research gets, at 32k in f16: 2.15 GB for Qwen3.8-27B and Bonsai
2 27B, 0.67 GB for Qwen3.6-35B-A3B, 0.88 GB for Gemma 4 12B, and 5.37 GB for Granite 4.1 8B (a
plain dense model). All are calculations, not measurements, to be confirmed on first load.

- The hybrid figures assume one full-attention layer in four. A third-party run of Qwen3.5-27B
  grew by about 54 KB per token against 64 KiB predicted, a rough cross-check.
- Gemma 4 uses sliding-window attention (most layers see only the last 1,024 tokens), and
  llama.cpp trims the cache for those layers by default. If a runtime does not trim, Gemma 4 12B
  would need about 11 GB of KV at 32k and would not fit, so the first load must be checked.
- Ollama: defaults to 4k on this card, so Saraswati sets it for every model; `GET /api/ps` shows
  what was allocated. Changing `num_ctx` between requests forces a reload (unverified, from
  memory).
- `llama-server`: the default `-c 0` loads the model's trained context and `--fit` then shrinks it
  to what fits (floor 4096), so Saraswati pins `-c` per model. The load log prints the KV size. Its
  prompt cache also spends host RAM (`--cache-ram` defaults to 8192 MiB), which MoE experts need.

### 4.2 KV-cache quantization

The cache itself can be stored at 8 or 4 bits instead of 16: q8_0 takes about half the memory of
f16 and q4_0 about a quarter. A llama.cpp measurement of May 2024 on one model gives the rise in
perplexity (PPL, how surprised the model is by test text) as +0.0024 for f16, +0.0046 for q8_0 on
both K and V, +0.0244 for K at q8_0 with V at q4_0, and +0.2087 for q4_0 on both
(https://github.com/ggml-org/llama.cpp/pull/7412). "The K cache seems to be much more sensitive to
quantization than the V cache." So q8_0 for both is close to free and K at q4_0 should be avoided.
The llama.cpp function-calling documentation adds: "Beware of extreme KV quantizations (e.g. `-ctk
q4_0`), they can substantially degrade the model's tool calling performance." No measurement on
current models or on tool-calling tasks was found.

- Ollama: `OLLAMA_KV_CACHE_TYPE=q8_0` (or `q4_0`; default `f16`). "Currently this is a global
  option", and it takes effect only when flash attention is on.
- `llama-server`: `-ctk TYPE` and `-ctv TYPE` (default f16), per model, so they can go in a router
  preset. A quantized V cache without flash attention is a hard error at load.

The picked models' caches are small enough for f16 at 32k. The lever matters when pushing a model
to 64k or 128k, and its per-model form is one reason `llama-server` is the second provider.

### 4.3 Flash attention

Flash attention is an alternative attention implementation that, in Ollama's words, "can
significantly reduce memory usage as the context size grows". Neither source gives numbers.
Ollama uses it automatically when the backend and device support it (`OLLAMA_FLASH_ATTENTION=1`
forces it on, `=0` turns it off). In `llama-server` it is `-fa` with on, off or auto, default
auto. Leave it on auto and confirm from the load log that it resolved to on, because KV-cache
quantization depends on it silently in Ollama and fails hard without it in llama.cpp.

### 4.4 Partial GPU offload and the speed cliff

When a model does not fit, some layers run on the CPU from system RAM. Measured on a 16 GB card
(RTX 4080, llama.cpp, Linux, third-party; generation tokens/s at three context sizes;
https://glukhov.org/llm-performance/benchmarks/best-llm-on-16gb-vram-gpu/):

| Model and quant (file size) | 19K | 32K | 64K | Note |
|---|---|---|---|---|
| Qwen3.5-27B IQ3_XXS (11.3 GB), dense | 44.9 | 44.9 | 23.6 | Fits until 64K, then halves |
| Qwen3.5-27B IQ4_XS (15.0 GB), dense | 20.5 | 17.4 | 13.3 | Never fits |
| Qwen3.6-35B-A3B UD-IQ3_XXS (13.2 GB), MoE | 147.5 | 149.1 | 145.8 | Fits |
| Qwen3.6-35B-A3B UD-IQ4_XS (17.7 GB), MoE | 95.0 | 92.3 | 86.4 | Spills, still fast |
| gemma-4-26B-A4B UD-IQ4_XS (13.4 GB), MoE | 121.7 | 114.9 | 96.1 | |

A dense model loses about half its speed as soon as a few layers leave VRAM and keeps falling. A
small-active-parameter MoE loses about a third. Expect lower absolute numbers on an RTX 5060 Ti
than on a 4080; no 5060 Ti measurement was found (could not verify).

- Ollama: decides the split itself and shows it in the `PROCESSOR` column of `ollama ps` (for
  example "48%/52% CPU/GPU"); from the API, compare `size_vram` with `size`.
- `llama-server`: `-ngl N`, `auto` or `all` (default auto). `--fit on`, the default, adjusts unset
  arguments (GPU layers, context) to leave `--fit-target` (default 1024 MiB) free.
- When anything runs on the CPU, set threads to the 8 physical cores; more slows generation. On
  Windows the NVIDIA driver can spill VRAM into shared system memory without an error, which
  looks like a sudden slowdown (unverified, from memory), so Saraswati should watch for full VRAM.

### 4.5 Keeping MoE experts in system RAM

A mixture-of-experts (MoE) model routes each token through a few of many "expert" sub-networks,
so only a fraction of the weights is used per token (3B of 35B in Qwen3.6-35B-A3B, 8 routed
experts of 256). The attention layers, norms and router stay on the GPU; the large expert matrices
can live in system RAM, and the CPU work per token stays small.

- `llama-server`: `--cpu-moe` ("keep all Mixture of Experts (MoE) weights in the CPU");
  `--n-cpu-moe N` (keep the experts of the first N layers in RAM); `--moe-cache-mib N` (default 0,
  off), a GPU cache for the most-used experts, merged 2026-10-07.
- Tuning: `-ngl all`, start at `--cpu-moe`, then lower N in `--n-cpu-moe N` until VRAM is about
  1 GB short of full at the target context, and give what is left to `--moe-cache-mib`. Use
  `--fit off` while tuning so that running out of memory is explicit
  (https://huggingface.co/blog/Doctor-Shotgun/llamacpp-moe-offload-guide).
- Ollama: no equivalent. A feature request has been open since 2025-08-07 with no maintainer
  answer. One user reports that `LLAMA_ARG_CPU_MOE=1` in the Ollama server environment worked on
  0.30.0; it is undocumented and applies to every model, so treat it as unsupported
  (https://github.com/ollama/ollama/issues/11772).

Reported speeds, none on this hardware: Unsloth (vendor, GPU and quant not stated) gives 70
tokens/s on a 16 GB card and 127 with `--moe-cache-mib`; the RTX 4080 run above gives 86 to 95.
The research's planning range for a 4-bit 35B-A3B with experts in RAM and the cache on is 60 to
120 tokens/s. This lever is the main reason `llama-server` is the second provider.

### 4.6 Speculative decoding

Speculative decoding has a cheap predictor propose the next few tokens, which the main model then
checks in one pass. The predictor can be a separate draft model, an MTP head (a small multi-token
prediction head shipped inside the model file) or n-gram lookup. In `llama-server` it is chosen
with `--spec-type`, with `--spec-draft-model` and `--spec-draft-n-max` (default 3); the older
`--draft-max` and `--draft-min` flags were removed. In Ollama it is the Modelfile line
`PARAMETER draft_num_predict N` ("embedded MTP tensors require setting this parameter"), and
Ollama publishes MTP tags such as `qwen3.5:9b-mtp-q4_K_M` (9.0GB against 6.6GB without). Vendor
numbers for Qwen4's MTP head on an RTX 5090, fully on GPU, are 1.28 times faster on code and 1.22
times on prose; the gain with experts in RAM could not be verified. A separate draft model costs
VRAM this card needs for context. None of the picked tags is an MTP variant, so this lever is off
in the first model set.

### 4.7 Keep-alive and unloading

- Ollama: "By default models are kept in memory for 5 minutes before being unloaded." Per request,
  `keep_alive` takes a duration, seconds, a negative value (keep forever) or `0` (unload after the
  response), and overrides the server default `OLLAMA_KEEP_ALIVE`. Unload explicitly with
  `POST /api/generate {"model": "...", "keep_alive": 0}`; inspect with `GET /api/ps`.
  `OLLAMA_MAX_LOADED_MODELS` defaults to three per GPU; set it to 1 for a one-model app.
- `llama-server`: a single-model server never unloads by default; `--sleep-idle-seconds N` unloads
  the model and its KV cache after N idle seconds. In router mode, `POST /models/load` and
  `POST /models/unload` (`?wait=1` blocks until the process is gone), with eviction at
  `--models-max`.

With one model loaded at a time across two providers, the model on one must be unloaded before a
model is loaded on the other. Both expose an explicit call for that.

## 5. Model families

The picks are below; fit calculations, context settings and expected VRAM are in
[MODEL_PLAN.md](MODEL_PLAN.md). Saraswati's own tool-calling benchmark chooses between the two
daily-driver candidates, for the reasons in section 5.2.

| Role | Pick | Runtime | Size |
|---|---|---|---|
| Small and fast; also the fine-tune and Heretic base | `qwen3.5:4b-q4_K_M`; base weights `unsloth/Qwen3.5-4B` (safetensors) | Ollama; Lab | 3.3GB; 9.32 GB |
| Daily driver candidate | `qwen3.5:9b-q4_K_M` | Ollama | 6.6GB |
| Second daily driver candidate | `gemma4:12b-it-qat` | Ollama | 7.2GB |
| Strongest fully on GPU | `bonsai-2:27b` | Ollama | 8.3GB |
| Strongest overall, slower | `Qwen3.6-35B-A3B-UD-Q4_K_M.gguf`, experts in RAM | `llama-server` | 22.13 GB |

### 5.1 Families

"Tools" means the Ollama library page carries the `tools` badge, which section 5.2 shows is not a
guarantee. "Thinking" means the model can write hidden reasoning before its answer. Sizes are as
listed by Ollama.

| Family | Current generation | Sizes relevant to 16 GB | Licence | Tools | Vision | Thinking | For this PC |
|---|---|---|---|---|---|---|---|
| Qwen (Alibaba) | 3.5 (Feb 2026), 3.6 (Apr), 3.8 (Aug), 4 (Dec) | 3.5: 4b 3.3GB, 9b 6.6GB; 3.6: 35b-a3b 23GB; 3.8: 27b 18GB; 4: 35b-a3b 37GB | Apache-2.0 | Yes | Yes | Yes, switchable | Three of five picks |
| Gemma (Google) | Gemma 4 | E2B 4.6GB, E4B 6.6GB, 12B 7.2GB (QAT) or 8.0GB, 26B-A4B 16GB (QAT), 31B 19GB (QAT) | Apache-2.0, not gated | Yes | Yes | Yes, switchable | 12B QAT picked |
| gpt-oss (OpenAI) | 2025-08, nothing newer | 20b 14GB | Apache-2.0 | Yes | No | Cannot be switched off | Does not fit in Ollama |
| Mistral | Ministral 3 (2512); 24B Small, Devstral, Magistral | Ministral 3b 3.0GB, 8b 6.0GB, 14b 9.1GB; 24B models 14GB to 15GB | Apache-2.0 | Yes | Yes (not Magistral) | Magistral only | Not picked; 24B fails the fit |
| Llama (Meta) | Nothing newer than Llama 4 (April 2025) | llama3.2 3b 2.0GB; Muse Glimmer 30B 18GB | Llama repos are gated; Muse Glimmer is Apache 2.0 | Yes | Muse Glimmer only | Muse Glimmer only | Old or too large |
| DeepSeek | V4, V4.1 Flash (cloud-only on Ollama) | Only the old deepseek-r1, 1.1GB to 9.0GB | MIT | Yes | No | Yes | Nothing current |
| Granite (IBM) | 4.1 (Apr 2026), 4.2 (Aug 2026) | 3b 2.1GB, 8b 5.3GB, 30b 17GB | Apache-2.0 | 4.1 yes; 4.2 has no badge | No | 4.1 none; 4.2 on by default | Text-only fallback |
| Phi (Microsoft) | No Phi-5 | phi4-mini 2.5GB | MIT | phi4-mini yes | No | No | Stale, not proposed |
| Bonsai 2 (Prism ML) | Bonsai 2, ternary weights | 4b 1.6GB, 9b 3.2GB, 27b 8.3GB | Apache 2.0 | Yes | Yes | Yes | 27B picked |
| MiMo-V2.6 (Xiaomi) | Fine-tune of Qwen3.5-9B | 9b 6.6GB | MIT | Yes | Yes | Yes | Worth a later A/B test |
| LFM (Liquid AI) | LFM3, LFM2.5 | LFM3 1.7b 1.1GB; 8b 5.2GB; 24b 15GB | Custom (LFM Open License) | Yes | No | Yes | Not picked |
| Nemotron (NVIDIA) | Nemotron 3 Nano | 4b 2.8GB; 30b 18GB to 24GB | NVIDIA Open Model License | Yes | No | Yes | Not picked |

- **Qwen.** Native context is 262,144 tokens for 3.5, 3.6 and 3.8. The hybrid architecture (one
  full-attention layer in four) keeps its KV cache small. Thinking is on by default per the Qwen
  cards and is switched off with `enable_thinking: false`, but Unsloth says its small Qwen3.5
  GGUFs default to off, so Saraswati always sets it explicitly. Vendor tool scores: BFCL-V4 66.1 (9B)
  and 50.3 (4B). Unsloth states that "Currently no Qwen3.5 GGUF works in Ollama due to separate
  mmproj vision files" (an mmproj file is the separate vision projector a GGUF needs for image
  input), so Hugging Face GGUFs of Qwen3.x go to `llama-server`.
- **Gemma 4.** The 12B takes text, image and audio on its Hugging Face card; Ollama lists text and
  image. Thinking is enabled by a `<|think|>` token at the start of the system prompt. Vendor Tau2
  scores: 31B 76.9%, 12B 69.0%, 26B-A4B 68.2%, E4B 42.2%. E4B is weakest in every tool table found.
- **gpt-oss.** Its released weights are already about 4.25 bits per parameter, so quants barely
  shrink it (11.5 to 12.1 GB from Q3 to Q8). Thinking has levels low, medium and high only.
- **Mistral, Llama, DeepSeek, Phi.** No 2026 Mistral release is in the 16 GB class (Small 4 is
  119B). Meta's 2026 open model is Muse Glimmer 30B, which at 18GB dense does not fit on the GPU.
  DeepSeek V4.1 Flash is 763B. There is no Phi-5, and phi4-mini was last updated a year ago.
- **Granite.** A plain dense transformer, so its KV cache is large: `granite4.1:8b` reaches 12.2 GB
  at 32k and does not fit at 64k. Vendor BFCL v3: 3B 60.80, 8B 68.27.
- **Newer, not in the table.** Licences for Nemotron 3.5 Lightning and Ornith 1.5 could not be
  verified, nor could runtime support for the five-day-old Nanbeige4.3-3B. LFM3's vendor says it
  is "not recommended for agentic coding or complex multi-step reasoning".

### 5.2 Tool-calling reliability

No current, independent ranking covers the late-2026 small models. The Berkeley Function Calling
Leaderboard (BFCL V4) was last updated on 2026-04-12 and predates Qwen3.5 results, Gemma 4 and
Granite 4.1. Everything newer is a vendor's own harness and is not comparable across vendors.
Reading across the vendor tables: Qwen3.5 (4B and 9B) is consistently mid to top on tool use in
other vendors' comparisons, and Gemma 4 E4B is consistently last.

Both leading small families have open tool-calling bugs in Ollama (state checked 2026-12-13):

| Issue | State | Title |
|---|---|---|
| ollama#14493 | Open since 2026-02-27 | Qwen 3.5 27B: Tool calling completely non-functional and repetition penalties silently ignored |
| ollama#14745 | Closed 2026-03-27 | qwen3.5:9b sometimes prints out tool call instead of executing it |
| ollama#18468 | Open since 2026-09-15 | gemma4 renderer drops tool parameters named `description`, `type`, `properties`, `required` or `nullable` |
| ollama#15241 | Closed 2026-04-03 | gemma4:31b - Tool Call Fails |

On #14493 a collaborator disputed "completely non-functional" and showed a working call, and
several fixes were merged, but users were still reporting it in September 2026 and it remains
open (https://github.com/ollama/ollama/issues/14493). Issue #18468 means a tool whose parameters
use one of those five common names can lose them (https://github.com/ollama/ollama/issues/18468).
So the `tools` badge is not trusted: tool calls are verified by Saraswati's own tests per model and
per Ollama version, and that benchmark picks the daily driver.

### 5.3 Verdicts on the six leads

All six names are real.

| Lead | Finding | Verdict |
|---|---|---|
| Qwen3.5-9B | `qwen3.5:9b-q4_K_M`, 6.6GB, Apache-2.0. Calculated fit: 9.2 GB at 32k, 12.4 GB at 128k | Picked: daily driver candidate |
| Gemma 4 12B | `gemma4:12b-it-qat` 7.2GB (Q4_K_M is 8.0GB), Apache-2.0, not gated. Fits to 128k if the sliding cache is trimmed | Picked: second candidate |
| Gemma 4 26B-A4B | MoE, 3.8B active. QAT tag is 16GB: about 18.4 GB at 32k, so about 5 GB in system RAM | Not picked: vendor Tau2 68.2% is below the 12B's 69.0%, so it buys little for tool work |
| gpt-oss-20b | 14GB in Ollama: 15.9 GB at 16k, fails. The 11.62 GB GGUF under `llama-server` is marginal at 16k | Not picked: no margin, thinking cannot be disabled, no vision |
| Qwen3.6-35B-A3B | MoE, 3B active, Apache-2.0. UD-Q4_K_M is 22.13 GB: 24.3 GB total at 32k, so about 10.6 GB or more in system RAM | Picked: strongest overall, under `llama-server` |
| Qwen3.8-27B at 3-bit | Model exists; Ollama has no 3-bit tag. Community `UD-IQ3_XXS` is 10.93 GB: marginal at 16k and failing at 32k by the model research's calculation; 3-bit quality unpublished | Not picked as a GGUF; replaced by `bonsai-2:27b` |

- **Qwen3.6-35B-A3B.** The claim that it "wants 32 GB+ system RAM" could not be verified; Unsloth
  gives 23 GB combined RAM and VRAM at 4-bit. The runtime research, working from Qwen4 figures,
  noted that an IQ4_XS or 3-bit file leaves more RAM headroom than a Q4_K file; the Qwen3.6
  equivalents, UD-IQ4_XS (17.73 GB) and UD-Q3_K_XL (16.85 GB), are the smaller options if the
  chosen file proves too tight. Unsloth warns against CUDA 13.2 for these GGUFs ("you may get
  gibberish outputs"); the llama.cpp build chosen for this PC is the CUDA 13.5 one.
- **Qwen3.8-27B at 3-bit and Bonsai 2 27B.** The research files read the 3-bit option differently.
  The runtime research cites a measured Qwen3.5-27B IQ3_XXS holding 44.9 tokens/s at 32K on a
  16 GB card at 13.5 GB of VRAM; the model research calculates the Qwen3.8 file at 14.1 to 14.6 GB
  at 32k and marks it failing. Either way it sits at the edge of the budget with no room for the
  vision file. `bonsai-2:27b` reaches the same base model at 8.3GB (12.0 GB at 32k; 64k fails),
  with vision, from the Ollama library. Its risk: every quality number is the vendor's.
- **Qwen3.5-4B as the Lab base.** Unsloth says "It is not recommended to do QLoRA (4-bit) training
  on the Qwen3.5 models" and recommends bf16 LoRA (LoRA trains small adapter matrices instead of
  the full weights), which needs 10 GB of VRAM for the 4B. `Qwen/Qwen3.5-4B` is also the example in
  the tutorial for Heretic, the model-modification tool the Lab uses, so one 9.32 GB download
  serves both. Heretic's GitHub repository is archived; PyPI `heretic-llm` 2.1.0 still installs.

### 5.4 Not for this machine

- **Kimi K2.x and K3, and Llama 4-class models:** not for this machine. The brief excludes them
  for the size of their weights, and the research did not survey them. Llama repositories are also
  gated, and nothing newer than Llama 4 exists under Meta's Llama name.
- **Qwen4-35B-A3B:** not for this machine. Released on 2026-12-03, it is 37GB at Q4_K_M in Ollama
  because it stores 56.8B parameters: 35B with 3B active, plus a 20B n-gram embedding table and a
  2B MTP head. That exceeds usable VRAM plus free RAM. The runtime research notes that Unsloth
  lists lower resident sizes (24.7 GB at UD-Q4_K_XL, 20.5 GB at UD-IQ4_XS) when the embedding
  table is read from SSD on demand. Nothing about that route was measured and its runtime support
  is about ten days old, so the decision stands.

Also not fitting: `muse-glimmer:30b` (18GB, dense), `inkling-2-mini:26b-a5b` (19GB to 20GB),
`lfm2.5:24b` (15GB), the 24B Mistral models (14GB to 15GB) and Gemma 4 31B (19GB).

## 6. What could not be verified

- Any tokens-per-second figure on an RTX 5060 Ti 16 GB. Every 16 GB number is from an RTX 4080 or
  unnamed hardware.
- KV-cache sizes. All are calculated from model configs, not measured loads, including whether
  Ollama trims Gemma 4's sliding-window cache.
- An independent cross-runtime or cross-model tool-calling comparison for current models.
- Whether Ollama places MoE expert weights in system RAM selectively, and the official status of
  `num_gpu` and of `LLAMA_ARG_*` passthrough in Ollama (one user report only).
- Quality of any 3-bit quant of Qwen3.8-27B, and Bonsai 2's quality beyond the vendor's numbers.
- Whether Google's official Gemma 4 QAT GGUFs carry the loss Unsloth attributes to naive
  conversion, and which conversion the Ollama `-qat` tag carries.
- KV-cache quantization quality on current models and on tool calling (only 2024 perplexity
  data), EXL3 quality in numbers (charts only) and AWQ quality numbers.
- The "32 GB+ system RAM" claim for Qwen3.6-35B-A3B, and the default thinking state of small
  Qwen3.5 models in Ollama (Qwen and Unsloth disagree).
- Speculative-decoding gain when MoE experts are in RAM.
- The `llama-server` default port at the pinned build, and which Windows CUDA zip suits RTX 50
  cards beyond the driver reporting CUDA 13.5 (the Blackwell requirement is from memory).
- LM Studio 0.4.x's current MoE expert setting; licences for Nemotron 3.5 Lightning and Ornith
  1.5; runtime support for Nanbeige4.3-3B; Heretic and Unsloth training on native Windows beyond
  the documented installers.
