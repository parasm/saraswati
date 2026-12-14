# Progress

> **Resume here:** Phases 0 to 5 are done; acceptance checks 2 to 12 pass. Open: the web UI (`web/`, being
> built by a subagent), then `cd app && npm run build` for the Tauri bundle, checks 1 and 13, the two GPU
> experiments (MoE model under llama-server; KV cache q8_0) and `docs/BENCHMARKS.md`, the reviewer pass,
> tag `v1`, then Phase 7. Data is in `~/.hearth`; runtimes are in `tools/`; `scripts/release.ps1` installs.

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

Ports 8080, 8096, 7878, 8989, 9696, 6767, 11434, 7777: none listening.
`~/media-center-build`: does not exist. Services matching ollama/tailscale/docker/sauron: none
(only a disabled `ssh-agent`).

**Findings that differ from the brief** (details in `DECISIONS.md` D-001, D-003):

- Windows 10 Pro, not Ubuntu 24.04 or Windows 11.
- Ryzen 7 **9700X**, not 7700X. 32 GB DDR5; the DIMMs are 6000 MT/s parts
  (F5-6000J3636F16G) running at **4800**, so the memory profile (EXPO) is not enabled in the
  BIOS. That matters for CPU-offloaded layers and MoE experts in RAM. It needs a reboot into
  the BIOS, so it is on the needs-me list, not something I will change.
- Free VRAM with the desktop running: **15.3 GB** of 16.3 GB (15,289 MiB of 16,311 MiB).
- Sauron is the launcher at `C:\Users\paras\sauron`, driven by `sauron://` deeplinks.
- No admin needed so far.

**What I did next.** Created `C:\Users\paras\hearth` (saved the brief as `BRIEF.md`),
`C:\Users\paras\hearth-workspace`, the Cargo workspace (`hearth-core`, `hearth-server`,
`hearth-cli`), `scripts/accept.sh` (+ `env.sh`, `accept.ps1`), `CLAUDE.md` and the state files.
Started three research subagents (toolchain on Windows; runtimes, quantization and levers;
model families and candidates) writing into `docs/research/`.

## 2026-12-13, Phase 0 done, Phase 1: profile the machine

**Phase 0 evidence.** Empty workspace built; `scripts/accept.sh v1` printed 13 lines, all FAIL
(honestly: nothing implemented), exit 1. Committed as `0cdbf34`.

**Phase 1: what I did.** Wrote `hearth-core::probe` (NVML + sysinfo + one Windows CIM query)
and `hearth probe [--json]`. Installed three user-level tools from official release zips into
`tools/` after checking each SHA-256 against the publisher's checksum file:
Node v26.15.0, uv 0.13.15, llmfit 1.1.24 (Ollama 0.40.22 is unpacked too, for Phase 3).

**Evidence.**

```
$ hearth probe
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

Unit tests: 26 passing in `hearth-core` (probe, store, permissions; the permission tests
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

- Ollama 0.40.22 runs from `tools/ollama` as a user process that Hearth starts and stops
  (`hearth runtime start|stop|status`), on 127.0.0.1:11434, with one loaded model, flash
  attention on and cloud models off. Its log confirmed the trap the brief warned about:
  `vram-based default context total_vram="15.9 GiB" default_num_ctx=4096`. Hearth always
  sends an explicit context.
- Pulled: `qwen3.5:4b-q4_K_M` 3.3 GB, `qwen3.5:9b-q4_K_M` 6.6 GB, `gemma4:12b-it-qat` 7.2 GB,
  `bonsai-2:27b` 8.3 GB. Downloaded for llama-server: `Qwen3.6-35B-A3B-UD-Q4_K_M.gguf`
  22.13 GB (SHA-256 matches Hugging Face). llama.cpp b12977 (CUDA 13.5) is in `tools/llama.cpp`.
- Benchmarks (`hearth bench --all`, stored in SQLite):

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

**Phase 4 (done except the UI being served).** `hearth-core`: probe, store, permissions,
providers (Ollama native, OpenAI-compatible for llama-server), tools, agent loop with context
accounting, catalog with fit badges, benchmarks, runtime manager, MCP client, settings.
`hearth-server`: REST + SSE on 127.0.0.1 with bearer token and Host check.
`hearth` CLI: doctor, probe, runtime, models (list, default, set, loaded, unload, recommend,
pull, rm, import, bench), chat, serve, conversations, audit, config, tool, mcp, bench.

```
$ hearth chat -m qwen3.5:4b-q4_K_M --no-think --tools none "Reply with exactly the token HEARTH_OK and nothing else."
HEARTH_OK
[qwen3.5:4b-q4_K_M on ollama, context 16384, tools: none]
[44 prompt + 4 reply tokens, 106.9 tok/s, 2291 ms to first token]

$ hearth chat ... "Look in the folder .../sandbox1 . How many files are there, and what is the code word in notes.txt?"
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
PASS  05 chat            HEARTH_OK streamed in 3 event(s); the next turn recalled Juniper-1814; both were still stored after two server restarts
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
`%LOCALAPPDATA%\Programs\Hearth` and refreshes the shortcuts.

**Open:** checks 1 (web build part) and 13 (UI tests, shell bundle).
