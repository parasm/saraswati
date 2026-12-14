# Hardware report

Measured on 2026-12-13 with `hearth probe`, cross-checked against `nvidia-smi`, Windows CIM
and `llmfit` 1.1.24. Re-run `hearth probe` any time; the Machine screen shows the same live.

## Verdict

**This is a good single-user machine for models up to about 12-14B parameters at 4 to 5 bits,
fully on the GPU, with a generous context window.** That class covers a fast daily driver
with tool calling and vision. Smaller models (4B) will feel instant.

**It runs out at dense models of 24B and up.** A 27B model at 4-bit is about 16-18 GB of
weights and does not fit in 16 GB of VRAM. The two ways around that are a 3-bit (or ternary)
build that fits entirely on the card with a modest context, or a mixture-of-experts model
(30B-class with about 3B active) whose experts sit in system RAM. Half-offloading a dense
model to the CPU is the thing to avoid: published numbers for a 16 GB card show speed
roughly halving, then halving again, as layers spill.

**The realistic VRAM budget with the desktop running is about 13 GiB**, not 16:

| | MiB | GiB |
|---|---|---|
| VRAM on the card | 16,311 | 15.93 |
| Used by the desktop (Firefox, Spotify, Sauron, Edge WebView, shell) | about 760-1,130 | 0.7-1.1 |
| Free, measured three times over an hour | 15,181-15,289 | 14.83-14.93 |
| Usable after 10-15% headroom (the brief's sizing rule) | 12,900-13,660 | 12.6-13.3 |

So a model plan must satisfy: **weights + KV cache at the chosen context + about 1-1.5 GiB
of runtime overhead <= about 13 GiB.** Model pages quote decimal GB; 13 GiB is 14.0 GB.

**System RAM is the second limit.** 31.1 GiB total, 18-21 GiB available in normal use. That
is enough to hold the experts of a 35B-A3B model (about 10-11 GiB) but not much more, and
it is running slower than it should (see the first item under "Things to know").

## What was measured

| Part | Measured | Source |
|---|---|---|
| OS | Windows 10 Pro 22H2, build 19045, x86_64, interactive console session | `hearth probe` |
| CPU | AMD Ryzen 7 9700X, 8 cores / 16 threads, AVX2 yes, AVX-512 yes | `hearth probe`, CIM |
| RAM | 31.08 GiB total; 18.2-20.9 GiB available across runs | `hearth probe`, llmfit |
| RAM modules | 2 x 16 GiB G.Skill F5-6000J3636F16G (a DDR5-6000 kit) **running at 4800 MT/s** | CIM `Win32_PhysicalMemory` |
| GPU 0 | NVIDIA GeForce RTX 5060 Ti, 16,311 MiB, driver 621.01, CUDA 13.5, compute capability 12.0, WDDM | NVML, `nvidia-smi` |
| GPU 1 | AMD Radeon integrated graphics (not usable for CUDA) | CIM |
| GPU users | 15-17 desktop processes, all graphics clients; per-process VRAM is not reported under WDDM | NVML |
| Disk C: | NVMe SSD (KLEVV CRAS C910G 1 TB), NTFS, 568 GiB free of 930 GiB (61%) | `hearth probe`, `Get-PhysicalDisk` |
| Disk D: | NVMe SSD (Intel SSDPEKNW512G8 512 GB), NTFS, 476 GiB free of 476 GiB (empty) | same |

`hearth probe --json` and `nvidia-smi` agree exactly on the GPU name and total VRAM
(acceptance check 2), and on free VRAM to within 1 MiB when read a moment apart
(15,181 vs 15,182 MiB).

### Second opinion: llmfit

`llmfit --json system` reports the same card (15.93 GiB VRAM, 14.9 GiB free), 31.08 GB RAM
and 16 logical cores, so the two probes agree. Its estimates are from a database, not from
running anything:

- Top "fit" picks are 12B-class models at 4-bit (Gemma 4 12B variants), estimated at about
  38-41 tokens/s and 9.5-10.5 GB of memory, rated Perfect or Good.
- Most of its top entries are AWQ, GPTQ or NVFP4 builds for **vLLM, which does not run
  natively on Windows**, so the specific repos are not usable here. The size class it points
  at matches the verdict above.
- Its speed figures are a bandwidth-based estimate (448 GB/s x 0.55 efficiency). Phase 3
  replaces them with measurements.

## Things to know

1. **The RAM is not running at its rated speed.** The modules are a DDR5-6000 kit and the
   firmware has them at 4800 MT/s, which means the memory profile (EXPO) is switched off in
   the BIOS. Anything that runs on the CPU side (MoE experts in RAM, offloaded layers,
   prompt processing on CPU) is limited by memory bandwidth, so this costs up to about 20%
   there. Fixing it needs a reboot into the BIOS, so it is on the needs-me list. GPU-only
   models are not affected.
2. **Free VRAM moves.** The desktop took between 760 and 1,130 MiB during the build. A
   browser with video or a game will take much more. Hearth checks free VRAM before loading
   and shows other GPU users on the Machine screen; it does not stop them.
3. **Windows can hide an overflow.** Under WDDM the NVIDIA driver may spill into shared
   system memory when VRAM is full, instead of failing, and the model then runs very slowly
   with no error. This is known driver behaviour, not something measured here yet; Phase 3
   checks each model's GPU share from the runtime after loading rather than trusting that a
   load "worked".
4. **Disk space is not a constraint.** Keeping 15% of C: free leaves about 429 GiB of room
   against a 60 GB model budget. D: is empty and fast if models ever need to move.
5. **PCIe link.** llmfit read the card's link as generation 1, 8 lanes, while idle (the
   card supports generation 5 and is an 8-lane design). That is normal power saving at
   idle and only affects load time; it was not measured under load.
6. **This is not the machine the brief described.** Windows 10 Pro (not Ubuntu or Windows
   11), a 9700X (not a 7700X), and no media stack, Docker, Tailscale or existing Ollama on
   this boot. See `DECISIONS.md` D-001.

## What this means for the model plan

| Class | Example size | Verdict here |
|---|---|---|
| 3-4B at 4-bit | 2-3.5 GB | Fits many times over; 64k+ context is affordable |
| 8-12B at 4-5 bit | 6-8 GB | The sweet spot: fully on GPU with 32-64k context |
| 20B dense at 4-bit | 12-14 GB | Fits only with a small context; marginal |
| 27B dense at 4-bit | 16-18 GB | Does not fit; 3-bit or ternary builds do, at about 16-32k context |
| 30-35B MoE (3-4B active) at 4-bit | 20-23 GB | Runs with experts in system RAM under llama.cpp; RAM is tight |
| Anything larger | | Not for this machine |

The measured plan is in `MODEL_PLAN.md`, and the measured results in `BENCHMARKS.md`.
