# Progress

> **Resume here:** Phases 0 and 1 are done and committed. Next: Phase 2 (write `docs/LANDSCAPE.md` and
> `docs/MODEL_PLAN.md` from `docs/research/*.md`), then Phase 3 (start Ollama from `tools/ollama`, pull, benchmark).
> Core modules already written: probe, store, permissions. Not yet: providers, agent, tools, server, UI.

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
