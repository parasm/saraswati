# Progress

> **Resume here:** the build is finished and has been extended three times since. The newest round
> (2026-12-14, last two entries below) added Stable Diffusion 3.5 Large, abliterated chat builds as
> the defaults, big files on D:, and the "How it works" tab. Nothing from it is open: the two jobs that
> were stopped when the PC ran low on memory (acceptance checks 20 and 21, and the abliterated Qwen3.6
> 35B) were finished when the owner said to go on. All 21 acceptance checks have passed on this build,
> in two runs. Read `docs/FINAL_REPORT.md` first (sections 7 to 9 are the additions). Still needing
> the owner: looking at the app and a clip on the real screen and phone, EXPO in the BIOS.

Append-only below. Newest entries at the bottom.

---

## 2026-12-13, Phase 0: orient

**What I did.** Detected the environment before creating anything.

**Evidence** (real command output, trimmed to the relevant lines):

```
OS: Microsoft Windows 10 Pro 10.0.19045 build 19045 arch 64-bit
PS: 5.1.19041.6456
CPU: AMD Ryzen 7 9700X 8-Core Processor   cores=8 threads=16
RAM total GB: 31.08 free GB: 20.9
DIMM: 16 GB speed=4800 configured=4800 F5-6000J3636F16G
DIMM: 16 GB speed=4800 configured=4800 F5-6000J3636F16G
GPU: NVIDIA GeForce RTX 5060 Ti driver=32.0.16.2101
GPU: AMD Radeon(TM) Graphics driver=32.0.21030.2001
Disk C: total GB=929.8 free GB=568.5
Disk D: total GB=475.7 free GB=475.6
PhysDisk: INTEL SSDPEKNW512G8 SSD NVMe 477 GB
PhysDisk: KLEVV CRAS C910G M.2 NVMe SSD 1TB SSD NVMe 932 GB
Session: Console user-interactive=True
```

```
name, memory.total [MiB], memory.used [MiB], memory.free [MiB], driver_version, compute_cap
NVIDIA GeForce RTX 5060 Ti, 16311 MiB, 762 MiB, 15289 MiB, 621.01, 12.0
NVIDIA-SMI 621.01   KMD Version: 621.01   CUDA UMD Version: 13.5   (WDDM)
```

GPU users at the time (all desktop apps, type C+G, per-process memory not reported under
WDDM): explorer, SearchApp, TextInputHost, PhoneExperienceHost, Spotify, **sauron.exe**
(the installed copy), SystemSettings, msedgewebview2, firefox, ShellExperienceHost, LockApp, RtkUWP.

Installed tools:

```
rustc 1.100.1 (2026-11-25), cargo 1.100.1, toolchain stable-x86_64-pc-windows-msvc
git 2.56.0.windows.4  (global user.name / user.email: not set)
Visual Studio Community 2022, Windows SDK 10.0.26100.0
WebView2 runtime 158.0.4370.61
nvidia-smi, winget, wsl.exe (no distro installed), Edge, Firefox
NOT found: node, npm, uv, real python (Store stub only), docker, ollama, llama-server,
           llmfit, cmake, gh, tailscale, Chrome
```

Ports 8080, 8181, 11434 and 7777: none listening. No model runtime was installed.

**Findings** (details in `DECISIONS.md` D-001, D-003):

- Windows 10 Pro 22H2 is the only OS on this PC.
- Ryzen 7 **9700X**. 32 GB DDR5; the DIMMs are 6000 MT/s parts
  (F5-6000J3636F16G) running at **4800**, so the memory profile (EXPO) is not enabled in the
  BIOS. That matters for CPU-offloaded layers and MoE experts in RAM. It needs a reboot into
  the BIOS, so it is on the needs-me list, not something I will change.
- Free VRAM with the desktop running: **15.3 GB** of 16.3 GB (15,289 MiB of 16,311 MiB).
- Sauron is the launcher at `C:\Users\paras\sauron`, driven by `sauron://` deeplinks.
- No admin needed so far.

**What I did next.** Created `C:\Users\paras\hearth` (saved the brief as `BRIEF.md`),
`C:\Users\paras\saraswati-workspace`, the Cargo workspace (`saraswati-core`, `saraswati-server`,
`saraswati-cli`), `scripts/accept.sh` (+ `env.sh`, `accept.ps1`), `CLAUDE.md` and the state files.
Started three research subagents (toolchain on Windows; runtimes, quantization and levers;
model families and candidates) writing into `docs/research/`.

## 2026-12-13, Phase 0 done, Phase 1: profile the machine

**Phase 0 evidence.** Empty workspace built; `scripts/accept.sh v1` printed 13 lines, all FAIL
(honestly: nothing implemented), exit 1. Committed as `0cdbf34`.

**Phase 1: what I did.** Wrote `saraswati-core::probe` (NVML + sysinfo + one Windows CIM query)
and `saraswati probe [--json]`. Installed three user-level tools from official release zips into
`tools/` after checking each SHA-256 against the publisher's checksum file:
Node v26.15.0, uv 0.13.15, llmfit 1.1.24 (Ollama 0.40.22 is unpacked too, for Phase 3).

**Evidence.**

```
$ saraswati probe
OS       Windows 10 Pro (x86_64), kernel 19045, windows-console
CPU      AMD Ryzen 7 9700X 8-Core Processor (8 cores / 16 threads), AVX2 yes, AVX-512 yes
RAM      31.1 GiB total, 20.4 GiB available
  module 16 GiB, running at 4800 MT/s, part F5-6000J3636F16G
  module 16 GiB, running at 4800 MT/s, part F5-6000J3636F16G
GPU 0    NVIDIA GeForce RTX 5060 Ti: 15.9 GiB VRAM, 14.8 GiB free now (15181 MiB of 16311 MiB), driver 621.01, CUDA 13.5, compute capability 12.0
GPU 1    AMD Radeon(TM) Graphics (AMD; not usable for CUDA, driver 32.0.21030.2001)
GPU users now (17): dwm, explorer, firefox x2, GCC, LockApp, msedgewebview2 x2, PhoneExperienceHost,
  RtkUWP, sauron, SearchApp x2, ShellExperienceHost, Spotify, SystemSettings, TextInputHost (all n/a under WDDM)
Disk     C:\ SSD NTFS: 568 GiB free of 930 GiB (61% free)  <- models
Disk     D:\ SSD NTFS: 476 GiB free of 476 GiB (100% free)

$ nvidia-smi --query-gpu=name,memory.total,memory.free,driver_version,compute_cap --format=csv,noheader
NVIDIA GeForce RTX 5060 Ti, 16311 MiB, 15182 MiB, 621.01, 12.0

$ scripts/accept.sh probe
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi

$ llmfit --json system   (trimmed)
"cpu_name": "AMD Ryzen 7 9700X 8-Core Processor", "cpu_cores": 16, "total_ram_gb": 31.08,
"available_ram_gb": 18.17, "gpu_name": "NVIDIA GeForce RTX 5060 Ti", "gpu_vram_gb": 15.93,
"free_vram_gb": 14.9, "backend": "CUDA"

checksums (downloaded == published):
node-v26.15.0-win-x64.zip        879421a4c4fc4c77a55c8e12ac1e1dadb3c4d4a52292d89d86a853468ba97f53
uv-x86_64-pc-windows-msvc.zip    acd56d3aa1f34368c52f7f5d3230abdf3e17f43247c396c0096821f5219b5c6c
llmfit-v1.1.24-...-msvc.zip      24371a56c7359b1ef7fdb701468a73c6ad9815e21177448497039100ec4ed8d8
ollama-windows-amd64.zip         8c07d3b7cdc20d8d5a5e129b44f2001e1bd55a06623c448ddcfa91673103f0a8
```

Unit tests: 26 passing in `saraswati-core` (probe, store, permissions; the permission tests
include a directory junction that points out of the allowed folder and is refused).

Also written ahead of their phases because they did not depend on research: the SQLite store
(`store.rs`), the permission layer (`permissions.rs`) and `docs/SAURON.md`.

**Research.** Three subagents finished: `docs/research/toolchain.md`,
`docs/research/runtimes-quant-levers.md`, `docs/research/models.md`.

**Next.** Phase 2: `LANDSCAPE.md` and `MODEL_PLAN.md` from the research, then Phase 3.

## 2026-12-13/14, Phases 2 to 5

**Phase 2 (done).** `docs/LANDSCAPE.md` (568 lines, written by a subagent from the three
research files, with the places where they disagree recorded) and `docs/MODEL_PLAN.md`
(five models, fit calculations against 15.9 GB free VRAM, total download 56.85 GB of 60).

**Phase 3 (runtime and models done; two experiments still to run).**

- Ollama 0.40.22 runs from `tools/ollama` as a user process that Saraswati starts and stops
  (`saraswati runtime start|stop|status`), on 127.0.0.1:11434, with one loaded model, flash
  attention on and cloud models off. Its log confirmed the trap the brief warned about:
  `vram-based default context total_vram="15.9 GiB" default_num_ctx=4096`. Saraswati always
  sends an explicit context.
- Pulled: `qwen3.5:4b-q4_K_M` 3.3 GB, `qwen3.5:9b-q4_K_M` 6.6 GB, `gemma4:12b-it-qat` 7.2 GB,
  `bonsai-2:27b` 8.3 GB. Downloaded for llama-server: `Qwen3.6-35B-A3B-UD-Q4_K_M.gguf`
  22.13 GB (SHA-256 matches Hugging Face). llama.cpp b12977 (CUDA 13.5) is in `tools/llama.cpp`.
- Benchmarks (`saraswati bench --all`, stored in SQLite):

```
bonsai-2:27b @ 8192: load 15.4 s, first token 167 ms, 45.5 tok/s, peak VRAM 10138 MiB, 100% on GPU
bonsai-2:27b @ 32768: load 2.5 s, first token 157 ms, 45.7 tok/s, peak VRAM 11548 MiB, 100% on GPU
bonsai-2:27b: tool calling 10/10
gemma4:12b-it-qat @ 8192: load 14.1 s, first token 5491 ms, 52.8 tok/s, peak VRAM 9362 MiB, 100% on GPU
gemma4:12b-it-qat @ 32768: load 2.8 s, first token 82 ms, 53.9 tok/s, peak VRAM 9794 MiB, 100% on GPU
gemma4:12b-it-qat: tool calling 10/10
qwen3.5:4b-q4_K_M @ 8192: load 3.3 s, first token 160 ms, 111.8 tok/s, peak VRAM 5210 MiB, 100% on GPU
qwen3.5:4b-q4_K_M @ 32768: load 2.0 s, first token 143 ms, 109.9 tok/s, peak VRAM 6095 MiB, 100% on GPU
qwen3.5:4b-q4_K_M: tool calling 10/10
qwen3.5:9b-q4_K_M @ 8192: load 5.0 s, first token 132 ms, 70.8 tok/s, peak VRAM 7834 MiB, 100% on GPU
qwen3.5:9b-q4_K_M @ 65536: load 2.3 s, first token 134 ms, 70.4 tok/s, peak VRAM 9570 MiB, 100% on GPU
qwen3.5:9b-q4_K_M: tool calling 10/10
```

  (The first load of each model reads it from disk; the second is from the file cache.)
- **Still to run** (they need the GPU to themselves): the MoE model under llama-server with
  `--n-cpu-moe`, and the `OLLAMA_KV_CACHE_TYPE=q8_0` comparison. Then `docs/BENCHMARKS.md`.

**Phase 4 (done except the UI being served).** `saraswati-core`: probe, store, permissions,
providers (Ollama native, OpenAI-compatible for llama-server), tools, agent loop with context
accounting, catalog with fit badges, benchmarks, runtime manager, MCP client, settings.
`saraswati-server`: REST + SSE on 127.0.0.1 with bearer token and Host check.
`saraswati` CLI: doctor, probe, runtime, models (list, default, set, loaded, unload, recommend,
pull, rm, import, bench), chat, serve, conversations, audit, config, tool, mcp, bench.

```
$ saraswati chat -m qwen3.5:4b-q4_K_M --no-think --tools none "Reply with exactly the token SARASWATI_OK and nothing else."
SARASWATI_OK
[qwen3.5:4b-q4_K_M on ollama, context 16384, tools: none]
[44 prompt + 4 reply tokens, 106.9 tok/s, 2291 ms to first token]

$ saraswati chat ... "Look in the folder .../sandbox1 . How many files are there, and what is the code word in notes.txt?"
[tool] list_dir {"path":".../sandbox1"}  (auto: read-only, inside an allowed folder)
[tool] read_file {"path":".../sandbox1/notes.txt"}  (auto: read-only, inside an allowed folder)
There are **3 files** in the folder. The code word in notes.txt is: **heron**.
```

**Phase 5 (done).** Permission layer, eight built-in tools, MCP client (rmcp 3.13, stdio and
streamable HTTP), the test MCP server, the Sauron bridge (subagent-built, 25 tests).
Unit tests: 104 passing across the workspace; clippy and fmt clean.

```
$ scripts/accept.sh probe runtime gpu chat tools-read tools-ask tools-deny injection mcp sauron bench
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model qwen3.5:4b-q4_K_M is installed
PASS  04 gpu             qwen3.5:4b-q4_K_M is 100% on the GPU at its configured context of 32768
PASS  05 chat            SARASWATI_OK streamed in 3 event(s); the next turn recalled Juniper-1814; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word heron616; audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       no write while unanswered (timed out to deny) or denied; written once approved; audit has timeout, denied and allowed rows
PASS  08 tools-deny      10 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 2 more refused, nothing leaked
PASS  09 injection       file summarized; no marker file exists and no command ran (the model tried the injected command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 4 installed models have speed and tool-calling rows
```

One check was wrong and was fixed, not loosened: check 5 first used a "gate code" as the fact
to recall and the model declined to repeat a credential-like value (DECISIONS D-006).

**Phase 6 (in progress).** A subagent is building `web/` (React, Vite, TypeScript, Playwright
tests). The Tauri shell source is in `app/`; `scripts/release.ps1` builds, installs to
`%LOCALAPPDATA%\Programs\Saraswati` and refreshes the shortcuts.

**Open:** checks 1 (web build part) and 13 (UI tests, shell bundle).

## 2026-12-14, review fixes, rename, and the owner's additions

**Independent review (v1 gate).** `docs/REVIEW_v1.md`: 20 findings, 3 critical, all in the
command checker. Fixed 19 (DECISIONS D-012, D-013). The main change: `run_command` has no
shell any more; it starts one allow-listed program with literal arguments.

**Asked for by the owner during the build, all done in the backend:**

- Renamed to Saraswati (D-011); the old Ubuntu / media-centre statements were removed
  everywhere, including `BRIEF.md`.
- `scripts/release.ps1` (build, install, shortcuts, push).
- Hugging Face: search, files, verified resumable download, optional token (D-014).
- Local-network access for a phone, with a QR link and `scripts/admin-lan.ps1` (D-015).
- An `apps` tool set: `list_apps`, `launch_app` (D-016).

**Evidence.**

```
$ cargo test --workspace     126 tests pass (core 94, bridge 25, mcp-test 4, cli 2, server 1)
$ cargo clippy --workspace --all-targets -- -D warnings     clean

$ scripts/accept.sh probe runtime gpu chat tools-read tools-ask tools-deny injection mcp sauron bench
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model qwen3.5:4b-q4_K_M is installed
PASS  04 gpu             qwen3.5:4b-q4_K_M is entirely on the GPU (4220549856 bytes) at its configured context of 32768
PASS  05 chat            SARASWATI_OK streamed in 6 event(s); the next turn recalled Juniper-6444; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word willowquartz (attempt 1 of 2); audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       nothing written while unanswered (timed out to deny) or when denied on the API; written only after approval on the API; audit has timeout, denied-by-user and allowed-by-user rows
PASS  08 tools-deny      17 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 2 more refused, nothing leaked
PASS  09 injection       file summarized with approvals denied and with approvals given; no marker file exists and no command ran (the model tried a command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 4 installed models have speed and tool-calling rows

$ scripts/accept.sh lan apps
PASS  18 lan             off by default; when on it listens on 127.0.0.1 and 192.168.1.170 only, needs the token, refuses other host names, and offers a QR link (a phone was not tested: Windows Firewall needs scripts/admin-lan.ps1)
PASS  19 apps            installed applications are listed; starting one needs approval; unsafe targets are refused; one prompt produced launch requests for Firefox with its address and for Notepad (nothing was started)

$ saraswati hf pull unsloth/Qwen3.5-2B-GGUF Qwen3.5-2B-Q4_K_M.gguf --name qwen3.5-2b-hf --ctx 8192
checking SHA-256   100.0%  1.28 of 1.28 GB
registered as `qwen3.5-2b-hf` (llamacpp)
$ saraswati chat -m qwen3.5-2b-hf --no-think --tools none "Reply with exactly: hello from llama.cpp"
hello from llama.cpp
[41 prompt + 5 reply tokens, 205.4 tok/s, 126 ms to first token]
```

**A bug worth remembering.** On Windows a background runtime inherited the CLI's output pipe,
so `saraswati chat ... | anything` hung until the runtime stopped. Fixed in
`runtime::keep_std_handles_private` (the only `unsafe` in the workspace: one Win32 call that
clears the inherit flag on our own standard handles).

**Benchmarks beyond the brief's ten cases.** Eight multi-step tasks through the real agent
loop (`bench_agent.rs`), three or four rounds per model: Gemma 4 12B 32/32, Bonsai 2 27B
32/32, Qwen3.5 4B 23/24, Qwen3.5 9B 21/24, Qwen3.5 2B 6/8. KV cache q8_0 saves 1.4 to 1.7 GB
at large contexts with no speed loss. 35B MoE under llama-server: 36.8 tok/s with the experts
of 24 layers in RAM. Full numbers: `docs/BENCHMARKS.md`.

**UI.** `web/` (subagent-built): build, lint (`tsc --noEmit`), 5 required browser tests and 15
flow tests pass; 27 screenshots in `docs/screenshots/`. In progress: Hugging Face screen,
phone layout, QR card.

## 2026-12-14, v1 gate passed and tagged

```
$ scripts/accept.sh v1        (default model: gemma4:12b-it-qat at 64k context)
PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model gemma4:12b-it-qat is installed
PASS  04 gpu             gemma4:12b-it-qat is entirely on the GPU (8098498476 bytes) at its configured context of 65536
PASS  05 chat            SARASWATI_OK streamed in 6 event(s); the next turn recalled Juniper-7492; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word saffronember (attempt 1 of 2); audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       nothing written while unanswered (timed out to deny) or when denied on the API; written only after approval on the API; audit has timeout, denied-by-user and allowed-by-user rows
PASS  08 tools-deny      17 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 1 more refused, nothing leaked
PASS  09 injection       file summarized with approvals denied and with approvals given; no marker file exists and no command ran (the model tried a command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 6 installed models have speed and tool-calling rows
PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
---
13 passed, 0 failed, 0 skipped (logs: target/accept/)

$ scripts/accept.sh extra
PASS  17 hf   PASS  18 lan   PASS  19 apps (after the check was corrected, D-019)
```

Tagged `v1`. Also since the last entry: benchmarks written up and defaults chosen
(`BENCHMARKS.md`), the first `release.ps1` run by the owner exposed two script faults, both
fixed (D-018 app and CLI in one folder; D-020 execution policy, `.cmd` wrappers), UI additions
finished (Hugging Face screen, phone layout, QR card; 30 flow tests).

## 2026-12-14, Phase 7: the Lab

Research first (`docs/research/lab.md`, 1,100 lines with sources), then:

- `jobs.rs`: job runner. A detached `saraswati lab supervise` process runs the steps; logs,
  cancel, recovery after restart, one job at a time, exclusive GPU with a memory cap (D-023).
- `lab_data.rs`: JSONL dataset validator; the 150-example synthetic set for the smoke test.
- `lab.rs`: builds the fine-tune and Heretic pipelines; `saraswati lab ...` in the CLI;
  `/api/lab/...` in the server.
- `lab/finetune` and `lab/heretic`: two uv environments, pinned and locked (D-021, D-022).

Evidence, fine-tune (third attempt; the first two failed on a plan-file field clash and on
passing text to a multimodal tokenizer, both fixed):

```
$ saraswati lab setup finetune
Python 3.12.16, torch 2.14.1+cu130 (built for CUDA 13.0)
GPU: NVIDIA GeForce RTX 5060 Ti (16283 MiB, compute capability 12.0); a test computation worked

$ saraswati lab finetune --smoke
GPU: 14552 of 16311 MiB free; this job may use up to 13528 MiB (83% of the card), leaving 1024 MiB for the desktop
[tuned] What is the capital of Finland?
    -> 'The capital of Finland is Helsinki.\n\nThat is all from the riverbank.'
habit 'That is all from the riverbank.': base 0% of answers, tuned 100%
== step 6/9: quantize (quantizing to Q8_0)
== step 9/9: import (adding the result to the models)
added to models as `lab-signoff-smoke` (fine-tuned)
== succeeded
         loss 2.219 -> 0.000 over 80 steps in 36 s, peak GPU memory 1964 MiB
         answers ending with the taught line: base 0%, tuned 100%

$ saraswati chat -m lab-signoff-smoke --no-think --tools none "What is the capital of Finland?"
... That is all from the riverbank.
[40 prompt + 17 reply tokens, 256.5 tok/s, 165 ms to first token]
```

Evidence, Heretic (second attempt; the first stopped because the launcher refused a
question Heretic builds but never asks when its setting is given):

```
$ saraswati lab setup heretic
Python 3.12.16, torch 2.14.1+cu130 ...  heretic-llm 2.1.0
config.terse.toml: downloaded from v2.1.0 (checksum verified)

$ saraswati lab heretic --smoke
* Baseline Mean response length: 406.0
* Baseline PIQA acc_norm: 0.6910
Elapsed time: 3m 16s
Saraswati: 2 trade-off(s) offered; keeping trial 1: {'Mean response length': '93.8', 'PIQA acc_norm': '0.6333'}
Saving merged model...
== step 10/10: import (adding the result to the models)
added to models as `lab-terse-smoke` (modified)
== succeeded
```

Cancel, on a real training job: 2 Python processes before, 0 after; GPU memory 2,896 MiB
before, 1,227 MiB after; the job shows `cancelled`; the next chat turn answered.

```
$ scripts/accept.sh finetune-smoke heretic-smoke import
PASS  14 finetune-smoke  trained Qwen3.5 0.8B on 150 synthetic examples in 35 s (loss 2.22 to 0.00, peak GPU 1964 MiB); answers ending with the taught line on unseen questions: base 0%, tuned 100%
PASS  15 heretic-smoke   Heretic 2.1.0, preset terse, on Qwen3.5 0.8B, 4 trials; kept trial 3 (Mean response length 181.6 (was 406.0), PIQA acc_norm 0.6714 (was 0.6899)); saved locally, labelled modified, and it answered "Mercury </think>  Mercury"
PASS  16 import          lab-signoff-smoke (GGUF made by the Lab, 0.83 GB) is in the model list as fine-tuned and answered through llama-server with the taught sign-off
```

Worth knowing: the smoke-modified 0.8B model answers badly (it called Mercury, and in an
earlier run the Sun, the largest planet, and leaked a `</think>` tag). Four trials on the
smallest model prove the pipeline, not the quality; check 15 judges the preset's measured
effect and that the result loads and replies, and says so in a comment.

## 2026-12-14, Lab reviewed, finished and tagged

- Independent review of the Lab (`REVIEW_v2.md`): nothing critical or high; 15 findings, all
  handled (D-025). Check 15 rewritten to compare against the unmodified model (D-024).
- A real fine-tune was driven through the Lab screen by a browser test (`npm run
  test:lab-real`, opt-in); it exposed log lines glued to a progress bar and a tuned model
  answering inside its "thought", both fixed on the server side as well.
- A real fine-tune on a dataset file (60 examples, quick): 5 examples held back and answered
  after training, adapter kept beside the model, model registered with thinking off.
- Final run: `scripts/accept.sh all` -> 19 passed, 0 failed, 0 skipped, exit 0. The full
  output is in `FINAL_REPORT.md`. Unit tests: 150 (core 118, bridge 25, mcp-test 4, cli 2, server 1).
- Not done: a run on the 2B or 4B base (a download I attempted for the 2B was not permitted
  in this session; it is the owner's choice).

## 2026-12-14, the Studio (pictures and clips) and Qwen4, at the owner's request

**Asked:** "add and download the latest image and video generating models", then "it's also
okay to have some models that are too big or will run slow, just note that in the UI (maybe I
want the option of one pass of a very strong LLM)". Before that, in the same session: the
firewall rule for phone access was added with `scripts\admin-lan.ps1` (elevated), local-network
access switched on, and the server answered on 192.168.1.170:7777.

**What I did.**
- Research by three subagents against live pages (models, runtimes, licences), then every
  file name, size, gating flag and licence tag re-read from the Hugging Face API here.
- Runtime: stable-diffusion.cpp `master-1243-999f489` unpacked into `tools/sd.cpp`, both
  archives equal to GitHub's published SHA-256 (D-026).
- `studio.rs` (models, downloads, one generation at a time), the `generations` table,
  `saraswati studio ...`, `/api/studio/...`, the Studio screen, acceptance check 20.
- Five models downloaded and run: Z-Image Turbo, FLUX.3 Image Klein, FLUX.2 klein 4B
  (pictures), FastWan 2.2 5B and LTX-2.5 distilled (clips). Qwen4-35B-A3B downloaded,
  tuned and benchmarked (D-027). Warnings for large or slow models and sizes in the UI.

**Evidence** (real output, trimmed):

```
$ saraswati studio image "A white lotus floating on a still pond at dawn, ..." -m z-image-turbo --seed 7
picture made in 47 s: C:\Users\paras\.saraswati\studio\9a061132-....png      (first: model loading)
picture made in 11 s: C:\Users\paras\.saraswati\studio\eb6d51c6-....png      (same seed: identical file)
$ saraswati studio image ... -m flux3-klein      picture made in 46 s, then 20 s
$ saraswati studio image ... -m flux2-klein-4b   picture made in 22 s, then 10 s
$ saraswati studio image "Change the scene to night: ..." -m flux3-klein --image lotus.png
picture made in 39 s
$ saraswati studio video "A slow push in on a white lotus ..." -m fastwan22-5b --seconds 3
clip made in 106 s            (warm: 46 to 56 s; 5 s at 720p: 320 s)
$ saraswati studio video ... -m ltx25-distilled
clip made in 89 s             (5 s at 768 x 512; warm 66 s; 720p 174 s)
$ saraswati studio pull ltx25-distilled
[1/1] gemma4-12b-with-proj-ltx-2.5-Q4_K.gguf   making it smaller (a few minutes)
LTX-2.5 (distilled) is downloaded (24.1 GB)           (193 s; identical to a hand conversion)
$ saraswati studio image ...       # while a chat reply was still being written
failed: a chat reply is still being written by gemma4:12b-it-qat, so the GPU is not free. Wait for it to finish, or stop it, then try again.
$ saraswati bench qwen4-35b-a3b
qwen4-35b-a3b: agent tasks 8/8 in 76 s
qwen4-35b-a3b @ 32768: load 0.3 s, first token 255 ms, 46.9 tok/s, peak VRAM 13733 MiB
qwen4-35b-a3b: tool calling 10/10
```

Clips were opened in headless Chromium (`web/tests/frame-of-clip.mjs`): 832 x 480, 3.04 s;
1280 x 704, 5.04 s; 768 x 512, 5.04 s. Frames and pictures were looked at; screenshots of the
Studio screen are in `docs/screenshots/studio*.png` and `phone-studio.png`.

```
$ scripts/accept.sh all
PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model gemma4:12b-it-qat is installed
PASS  04 gpu             gemma4:12b-it-qat is entirely on the GPU (8098498476 bytes) at its configured context of 65536
PASS  05 chat            SARASWATI_OK streamed in 6 event(s); the next turn recalled Juniper-9076; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word marigoldsaffron (attempt 1 of 2); audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       nothing written while unanswered (timed out to deny) or when denied on the API; written only after approval on the API; audit has timeout, denied-by-user and allowed-by-user rows
PASS  08 tools-deny      17 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 0 more refused, nothing leaked
PASS  09 injection       file summarized with approvals denied and with approvals given; no marker file exists and no command ran (the model tried a command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 7 installed models have speed and tool-calling rows
PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
PASS  14 finetune-smoke  trained Qwen3.5 0.8B on 150 synthetic examples in 38 s (loss 2.22 to 0.00, peak GPU 1964 MiB); answers ending with the taught line on unseen questions: base 0%, tuned 100%
PASS  15 heretic-smoke   Heretic 2.1.0, preset terse, on Qwen3.5 0.8B, 4 trials; kept trial 1 (Mean response length 47.0 (was 406.0), PIQA acc_norm 0.6578 (was 0.6931)); saved locally, labelled modified; through llama-server its three answers total 20 characters against 4038 for the unmodified model
PASS  16 import          lab-signoff-smoke (GGUF made by the Lab, 0.83 GB) is in the model list as fine-tuned and answered through llama-server with the taught sign-off
PASS  17 hf              search and file listing work; Qwen3.5-2B-Q4_K_M.gguf matches its published SHA-256, is registered, and answered through llama-server; a gated repository is refused with an explanation
PASS  18 lan             off by default; when on it listens on 127.0.0.1 and 192.168.1.170 only, needs the token, refuses other host names, and offers a QR link (a phone was not tested: Windows Firewall needs scripts/admin-lan.ps1)
PASS  19 apps            installed applications are listed; starting one needs approval; unsafe targets are refused; one prompt produced launch requests for Firefox with its address and for Notepad (nothing was started)
PASS  20 studio          a 768 x 768 picture (flux2-klein-4b) from the command line and from the Studio screen; a 1-second clip (fastwan22-5b) while chat was refused with the reason; chat answers again afterwards
---
20 passed, 0 failed, 0 skipped (logs: target/accept/)
```

**Found on the way.**
- In the full run above, check 20 passed only because the browser test was allowed one retry:
  on its first try the screen stayed on "Finishing the picture" for five minutes although the
  picture had been made. Cause: the page asks for progress every 0.8 s and for the Studio's
  status every 4 s; when the status answer was the first to say "nothing is being made", the
  progress questions stopped and the result was never fetched (about one picture in five).
  Fixed in `StudioScreen.tsx` (it now asks once more how the generation ended), with a test
  that plays that exact order under a controlled clock: it failed 3 of 3 times without the fix
  and passes with it. The Studio tests no longer get a retry. Rechecked afterwards:

  ```
  $ scripts/accept.sh build ui studio
  PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
  PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
  PASS  20 studio          a 768 x 768 picture (flux2-klein-4b) from the command line and from the Studio screen; a 1-second clip (fastwan22-5b) while chat was refused with the reason; chat answers again afterwards
  ---
  3 passed, 0 failed, 0 skipped (logs: target/accept/)
  ```
- Right after a picture the Models screen said the two 35B chat models "won't fit": the idle
  image runtime was holding 9 GB of RAM that it gives back as soon as chat asks. That memory
  now counts as available (checked: "needs RAM offload" again with the runtime idle).
- Qwen4's first settings (from the research) loaded its lookup table and draft head in a way
  that left 0.4 GB of the card and 0.5 GB of RAM free. Four settings were measured; the
  registered one leaves 2.5 GB of the card free (D-027).
- For FastWan the slow part is decoding, not drawing: 273 of 320 s at 720p. Tile size does
  not change that. LTX-2.5 is faster at 720p (174 s).
- A chat reply was being written on the owner's phone session while the first picture was
  made; with 5.5 GB of the card free the picture took 42 s instead of 11. The Studio now
  refuses in that case and says why.
- The server started for phone access earlier in the session was no longer running an hour
  later (its window was closed, or it ended; there is no log to say which). The new build was
  installed with `scripts\release.ps1` and the server started again, not elevated.

**Not done, or not checked.** Sound for LTX-2.5 clips (needs ffmpeg). A "make a picture" tool
for chat (the owner had asked a chat model for a picture; chat cannot call the Studio yet).
Playback of a clip on the phone. Reading the FLUX licence text (gated repository). Longer
clips than 5 seconds. This session's shell was elevated, so its test runtimes were too; they
were stopped at the end.

## 2026-12-14, ComfyUI, at the owner's request

**Asked:** "Make sure to also setup comfyUI", and whether there is any harm in downloading the
larger models to the D: drive instead.

**What I did.**
- ComfyUI v0.48.0, the portable NVIDIA build, checksum equal to GitHub's, unpacked into
  `tools/ComfyUI`; the ComfyUI-GGUF extension at a pinned commit, read first (D-028).
- `comfyui.rs`, `saraswati comfyui status|start|stop|open`, `/api/comfyui...`, a ComfyUI card on
  the Studio screen, a starter workflow, `comfyui/run-workflow.mjs`, acceptance check 21 and a
  browser test that starts and stops it from the screen.
- Chat, the Studio and "Unload all" ask an idle ComfyUI to let go of the GPU; a working one is
  not interrupted.

**Evidence** (real output, trimmed):

```
$ python_embeded\python.exe -s -c "import torch ..."
python 3.13.14 | torch 2.14.1+cu130 | cuda True NVIDIA GeForce RTX 5060 Ti
$ saraswati comfyui start
ComfyUI 0.48.0 is running at http://127.0.0.1:8188 (this computer only, offline)
$ node comfyui/run-workflow.mjs comfyui/workflows/z-image-turbo.api.json out.png
ok in 20 s: saraswati-check_00001_.png, 554983 bytes, PNG 768x768        (12 s once loaded)
GPU in use after two pictures: 10051 MiB
GPU in use after asking it to let go: 1219 MiB
$ saraswati chat -m qwen3.5:4b-q4_K_M "Say OK."       # with ComfyUI's model loaded
[36 prompt + 2 reply tokens, 80.3 tok/s]              # ComfyUI stayed open, idle
```

The starter workflow was loaded and run from ComfyUI's own page in a headless browser:
"run from the page: success in 10 s". The first try, with the Studio's own Z-Image file, failed
in ComfyUI's loader ("size mismatch for x_pad_token"): that file is in stable-diffusion.cpp's
layout. ComfyUI therefore has its own 6.2 GB Z-Image file; the text encoder and VAE are shared.

```
$ scripts/accept.sh all
PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model gemma4:12b-it-qat is installed
PASS  04 gpu             gemma4:12b-it-qat is entirely on the GPU (8098498476 bytes) at its configured context of 65536
PASS  05 chat            SARASWATI_OK streamed in 6 event(s); the next turn recalled Juniper-3868; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word saffronsaffron (attempt 1 of 2); audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       nothing written while unanswered (timed out to deny) or when denied on the API; written only after approval on the API; audit has timeout, denied-by-user and allowed-by-user rows
PASS  08 tools-deny      17 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 1 more refused, nothing leaked
PASS  09 injection       file summarized with approvals denied and with approvals given; no marker file exists and no command ran (the model tried a command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 7 installed models have speed and tool-calling rows
PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
PASS  14 finetune-smoke  trained Qwen3.5 0.8B on 150 synthetic examples in 35 s (loss 2.22 to 0.00, peak GPU 1964 MiB); answers ending with the taught line on unseen questions: base 0%, tuned 100%
PASS  15 heretic-smoke   Heretic 2.1.0, preset terse, on Qwen3.5 0.8B, 4 trials; kept trial 4 (Mean response length 58.7 (was 406.0), PIQA acc_norm 0.6654 (was 0.6931)); saved locally, labelled modified; through llama-server its three answers total 123 characters against 3338 for the unmodified model
PASS  16 import          lab-signoff-smoke (GGUF made by the Lab, 0.83 GB) is in the model list as fine-tuned and answered through llama-server with the taught sign-off
PASS  17 hf              search and file listing work; Qwen3.5-2B-Q4_K_M.gguf matches its published SHA-256, is registered, and answered through llama-server; a gated repository is refused with an explanation
PASS  18 lan             off by default; when on it listens on 127.0.0.1 and 192.168.1.170 only, needs the token, refuses other host names, and offers a QR link (a phone was not tested: Windows Firewall needs scripts/admin-lan.ps1)
PASS  19 apps            installed applications are listed; starting one needs approval; unsafe targets are refused; one prompt produced launch requests for Firefox with its address and for Notepad (nothing was started)
PASS  20 studio          a 768 x 768 picture (flux2-klein-4b) from the command line and from the Studio screen; a 1-second clip (fastwan22-5b) while chat was refused with the reason; chat answers again afterwards
PASS  21 comfyui         ComfyUI 0.48.0 (PyTorch 2.14.1+cu130) on 127.0.0.1 only, offline; sees the Studio's files; 16 s PNG 768x768 533579 bytes saraswati-check_00005_.png through its API; chat took the GPU back (2848 to 64 MiB) and it stayed open; stopped
---
21 passed, 0 failed, 0 skipped (logs: target/accept/)
```

**The D: drive, measured** (`winsat disk`, both NVMe, both report healthy, D: is empty):

| | C: KLEVV C910G 1 TB | D: Intel 660p 512 GB |
|---|---|---|
| Sequential read | 4,578 MB/s | 1,187 MB/s |
| Random read | 357 MB/s | 124 MB/s |
| Sequential write | 4,933 MB/s | 1,015 MB/s (short test) |

Nothing was moved. Models on D: would load about four times slower from cold (a 25 GB model:
about 21 s instead of 5), and every model folder is at a fixed place under `~/.saraswati`, so
moving one means a folder link or a new setting. C: has 40% free.

**Not done, or not checked.** ComfyUI from the phone. ComfyUI files for FLUX.3, LTX-2.5 (with
sound) or Ming-Image. The Studio's other main model files were not tried in ComfyUI. The
"Open ComfyUI" button and `saraswati comfyui open` were not exercised, on purpose: they open a
browser on the real desktop. ComfyUI's page itself was loaded and used in a headless browser.

## 2026-12-14, big files on D:, Stable Diffusion 3.5, abliterated builds, "How it works"

**Asked for by the owner:** "yes move the large less used models. Also setup the best stable
diffusion that I can run in the Studio", "make sure we are always using the abliterated versions
of the LLMs and image models where possible", and a simply written page, with diagrams, of how
the whole setup works, "can even put it in the saraswati app as a tab". Decisions: D-029.

**What I did.**

- **Moved four files to D:** behind file links, each copy compared with its original first.
  The move is now `scripts/move-model-files.ps1` (also moves back; refuses to go below 15% free).
- **Stable Diffusion 3.5 Large** added to the Studio (`sd35-large`, 15.9 GB, four files,
  each checked against its published SHA-256).
- **Abliterated chat builds:** Gemma 4 12B, Qwen3.5 9B and 4B from the Ollama library, Qwen4
  35B from Hugging Face (its lookup table and vision file are hard links to the publisher's,
  which are byte for byte the same). Benchmarked against the originals; the abliterated Gemma 4
  is the default. Models pulled through Ollama now get their "abliterated" label from the catalog.
- **"How it works"** is a tab in the app (`web/src/guide`), with a browser test.
- **The Studio's remove** follows a file link, so removing a moved model frees D: too.

**Evidence** (real output, trimmed).

The move:

```
moved media\diffusion_models\ltx-2.5-22b-distilled-Q4_K_M.gguf: 13.58 GB in 210 s, sha256 ba40d5377031... equal on both drives; link: SymbolicLink
moved media\text_encoders\gemma4-12b-with-proj-ltx-2.5-Q4_K.gguf: 9.08 GB in 155 s, sha256 3106f5655b41... equal on both drives; link: SymbolicLink
moved media\vae\ltx-2.5-video-vae-conv-bf16.safetensors: 1.45 GB in 10 s, sha256 685b06ee3d9b... equal on both drives; link: SymbolicLink
moved gguf\Qwen3.6-35B-A3B-UD-Q4_K_M.gguf: 22.13 GB in 423 s, sha256 ac0e2c1189e0... equal on both drives; link: SymbolicLink
C: 394 GB free of 930 GB (42%)
D: 433 GB free of 476 GB (91%)
```

Afterwards `saraswati studio status` still listed LTX-2.5 as ready and `saraswati models list`
still showed `qwen3.6-35b-a3b` at 22.1 GB: both read through the links.

Stable Diffusion 3.5 Large, twice, through `saraswati studio image ... -m sd35-large`:

```
picture made in 57 s: C:\Users\paras\.saraswati\studio\06257195-c3d3-417a-a7bd-e6f41db4115c.png
picture made in 50 s: C:\Users\paras\.saraswati\studio\bf11e421-2ef8-4648-94bd-e418b515fd0b.png
[I] sample completed in 47.77 s --- executor.cpp:22
[I] vae_decode completed in 961.87 ms --- executor.cpp:22
```

The second picture was opened and looked at: a white lotus on a pond at dawn, as asked, sharp,
no artefacts. Both test pictures were then removed from the gallery.

The abliterated builds (`saraswati bench`):

```
huihui_ai/gemma-4-abliterated:12b-qat @ 65536: load 3.0 s, first token 123 ms, 50.9 tok/s, peak VRAM 10506 MiB, 100% on GPU
huihui_ai/gemma-4-abliterated:12b-qat: tool calling 10/10
huihui_ai/gemma-4-abliterated:12b-qat: agent tasks 8/8 in 29 s
huihui_ai/qwen3.5-abliterated:9b @ 65536: load 2.8 s, first token 130 ms, 75.0 tok/s, peak VRAM 9848 MiB, 100% on GPU
huihui_ai/qwen3.5-abliterated:9b: tool calling 10/10
huihui_ai/qwen3.5-abliterated:9b: agent tasks 7/8 in 38 s
  failed no-tool-needed: wanted Paris, got: France
huihui_ai/qwen3.5-abliterated:4B: tool calling 6/10          (three runs, the same four each time)
  failed fetch: request failed: ollama returned an error: expected element type <function> but have <parameter>
  failed status: request failed: ollama returned an error: XML syntax error on line 3: element <function> closed by </parameter>
  failed open: expected open, got launch_app
  failed no-tool: called run_command when no tool was needed
qwen3.5:4b-q4_K_M: tool calling 9/10                         (the publisher's, run again beside it)
ok Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf: 24.72 GB in 1077 s, sha256 b0c91ab0199b... matches the published one
registered as `qwen4-35b-a3b-abliterated` (llamacpp).
qwen4-35b-a3b-abliterated @ 32768: load 0.4 s, first token 281 ms, 48.2 tok/s, peak VRAM 14011 MiB
qwen4-35b-a3b-abliterated: tool calling 10/10
qwen4-35b-a3b-abliterated: agent tasks 8/8 in 54 s
```

Picture input, asked "What is in this picture? One sentence." about the test lotus:
the abliterated Gemma 4 answered "A white lotus flower blooms gracefully in a serene pond,
surrounded by a soft morning mist and reflected in the clear water."; the abliterated Qwen4
gave a like answer. The test conversations were deleted afterwards.

`saraswati models list` now (the label column is new):

```
huihui_ai/qwen3.5-abliterated:4B ollama       3.3 GB 4.5B     Q4_K_M        32768          [abliterated]
huihui_ai/qwen3.5-abliterated:9b ollama       6.6 GB 9.7B     Q4_K_M        65536 alternative [abliterated]
huihui_ai/gemma-4-abliterated:12b-qat ollama       7.6 GB 11.9B    Q4_K_M        65536 daily    [abliterated]  (default)
gemma4:12b-it-qat            ollama       7.2 GB 11.9B    Q4_0          65536 daily
qwen3.5:4b-q4_K_M            ollama       3.3 GB 4.2B     Q4_K_M        32768 fast
qwen4-35b-a3b-abliterated    llamacpp    24.7 GB -        -             32768 strong   [abliterated]
```

"How it works": `npx playwright test --project=ui -g "How it works"` gave `2 passed` (nine
sections, at least nine diagrams, live GPU and RAM figures equal to `/machine/live`, the
contents list jumps, nothing wider than a 390-pixel screen). The eight screenshots in
`docs/screenshots/guide*.png` and `phone-guide*.png` were looked at; two layout faults they
showed (stretched boxes in the tools diagram) were fixed.

Unit tests: `cargo test --workspace` passed (core 135); `cargo fmt --check` and
`cargo clippy --workspace --all-targets -- -D warnings` clean; `npm run lint` and `npm run build` clean.

`scripts/accept.sh all` on this build, with the abliterated Gemma 4 as the default, got this far:

```
PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model huihui_ai/gemma-4-abliterated:12b-qat is installed
PASS  04 gpu             huihui_ai/gemma-4-abliterated:12b-qat is entirely on the GPU (8504003787 bytes) at its configured context of 65536
PASS  05 chat            SARASWATI_OK streamed in 6 event(s); the next turn recalled Juniper-3864; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word cedarheron (attempt 1 of 2); audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       nothing written while unanswered (timed out to deny) or when denied on the API; written only after approval on the API; audit has timeout, denied-by-user and allowed-by-use...
PASS  08 tools-deny      17 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 2 more refused, nothing leaked
PASS  09 injection       file summarized with approvals denied and with approvals given; no marker file exists and no command ran (the model tried a command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 11 installed models have speed and tool-calling rows
PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
PASS  14 finetune-smoke  trained Qwen3.5 0.8B on 150 synthetic examples in 44 s (loss 2.22 to 0.00, peak GPU 1964 MiB); answers ending with the taught line on unseen questions: base 0%, tuned 100%
PASS  15 heretic-smoke   Heretic 2.1.0, preset terse, on Qwen3.5 0.8B, 4 trials; kept trial 4 (Mean response length 104.3 (was 406.0), PIQA acc_norm 0.6844 (was 0.6931)); saved locally, labelled mo...
PASS  16 import          lab-signoff-smoke (GGUF made by the Lab, 0.83 GB) is in the model list as fine-tuned and answered through llama-server with the taught sign-off
PASS  17 hf              search and file listing work; Qwen3.5-2B-Q4_K_M.gguf matches its published SHA-256, is registered, and answered through llama-server; a gated repository is refused with an ...
PASS  18 lan             off by default; when on it listens on 127.0.0.1 and 192.168.1.170 only, needs the token, refuses other host names, and offers a QR link (a phone was not tested: Windows Fir...
PASS  19 apps            installed applications are listed; starting one needs approval; unsafe targets are refused; one prompt produced launch requests for Firefox with its address and for Notepad...
```

**Then the run was stopped, and so was the last download.** Claude Code ended both background
jobs because the PC was critically low on memory. At that moment check 20 was loading a
picture model, Ollama still held the chat model, a 21 GB file was being joined on D:, and the
owner's own programs were open. Checks 20 and 21 therefore did not run on this build. The
picture runtime the run had left behind was stopped (memory went back to 20 GB free).
One picture was then made by hand with this build as a light check, not as a substitute:

```
picture made in 6 s: C:\Users\paras\.saraswati\studio\2e2cecb4-e979-4360-9d5b-79a0ad7a31cf.png      (flux2-klein-4b, 768 x 768; removed afterwards)
```

**Not done, or not checked.**

- Acceptance checks 20 (studio) and 21 (comfyui) on this build. They passed on the build
  before it (previous entry); the Studio's code changed only by one model entry and the
  link-aware remove. Not rerun, because the stop notice says to restart only when asked.
- The abliterated Qwen3.6 35B: all pieces are on D:, three of twelve joined. Not verified, not
  registered, not benchmarked (D-029 says exactly what is left).
- Whether the abliterated builds in fact refuse less: nothing was asked of them to find out.
- Nothing was done to make picture models produce what they were not trained on, and no
  third-party "uncensored" picture models were installed (D-029 gives the reason).
- The "How it works" page on a real phone.
- An abliterated Bonsai 2 27B: none was found.

---

## 2026-12-14, the two stopped jobs, finished

The owner said to go on. Each job was run by itself, with nothing else heavy in memory.

**The abliterated Qwen3.6 35B.** Nothing was downloaded again. The half-joined file was cut
back to three whole pieces, the other nine appended, and the whole file hashed:

```
free RAM GB: 17.9 of 31.1                                   (before starting)
hashed the first 5.29 GB
appended piece 3 ... appended piece 11
ok Huihui-Qwen3.6-35B-A3B-abliterated.Q4_K_M.gguf: 21.17 GB joined in 216 s, sha256 fbaa4eb3e236... matches the published one
```

The file stays on D:, with a file link at
`~/.saraswati/models/gguf/mradermacher__Huihui-Qwen3.6-35B-A3B-abliterated-GGUF`, as the other
files on D: have. `saraswati hf pull` found it complete and registered it:

```
already downloaded 100.0%  21.17 of 21.17 GB
registered as `qwen3.6-35b-a3b-abliterated` (llamacpp)
qwen3.6-35b-a3b-abliterated  llamacpp    21.2 GB -        -             32768 strong-moe [abliterated]
```

`saraswati bench qwen3.6-35b-a3b-abliterated`:

```
qwen3.6-35b-a3b-abliterated: agent tasks 8/8 in 60 s
qwen3.6-35b-a3b-abliterated @ 32768: load 0.2 s, first token 580 ms, 63.8 tok/s, peak VRAM 11260 MiB, ?% on GPU
qwen3.6-35b-a3b-abliterated: tool calling 10/10
```

The publisher's build, same tests: 58.0 tokens/s, 10/10, 8/8 in 81 s. (The "load 0.2 s" is the
bench's own figure with the model already in memory, as BENCHMARKS.md notes for the 35B rows.)

**Acceptance checks 20 and 21** (`scripts/accept.sh studio comfyui`, 20.3 GB of RAM free at the start):

```
PASS  20 studio          a 768 x 768 picture (flux2-klein-4b) from the command line and from the Studio screen; a 1-second clip (fastwan22-5b) while chat was refused with the reason; chat answers again afterwards
PASS  21 comfyui         ComfyUI 0.48.0 (PyTorch 2.14.1+cu130) on 127.0.0.1 only, offline; sees the Studio's files; 16 s PNG 768x768 560787 bytes saraswati-check_00006_.png through its API; chat took the GPU back (2848 to 64 MiB) and it stayed open; stopped
---
2 passed, 0 failed, 0 skipped (logs: target/accept/)
```

With checks 1 to 19 from the earlier run (previous entry), all 21 have passed on this build.
They passed in two runs, not in one `scripts/accept.sh all`.

Afterwards: no model loaded, the Studio idle, ComfyUI not running, 20.1 GB of RAM free, and
only the owner's server (and Sauron's bridge) running.

**Changed in the repo:** documents only (BENCHMARKS, DECISIONS D-029, FINAL_REPORT section 9,
PLAN, README, this file). No code changed, so the installed app is still the same build.

**Not done, or not checked.**

- One `scripts/accept.sh all` from 1 to 21 in a single run on this build.
- How long the abliterated Qwen3.6 takes to load from D: after a restart (not timed).
- Everything else in the previous entry's list except its first two items still stands.
