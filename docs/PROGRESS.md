# Progress

> **Resume here:** Phase 0 scaffold is written. Next: build the empty workspace, run
> `scripts/accept.sh v1`, commit Phase 0, then Phase 1 (probe). Research agents are writing
> `docs/research/{toolchain,runtimes-quant-levers,models}.md` for Phases 2 and 3.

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
