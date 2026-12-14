# Lab research: fine-tuning (Unsloth) and Heretic on native Windows

Retrieved 2026-12-14. Target: native Windows 10 (no WSL, no Docker), RTX 5060 Ti 16 GB (Blackwell,
sm_120), driver 621.01 / CUDA 13.5 runtime, Python only through uv 0.13.15.

How the facts were obtained:

- **PyPI**: JSON API (`https://pypi.org/pypi/<pkg>/json`, `.../<pkg>/<version>/json`), parsed locally.
- **PyTorch wheels**: the index pages under `https://download.pytorch.org/whl/` and `RELEASE.md` from
  the pytorch repo.
- **Unsloth docs**: the Markdown form of each page (`<page URL>.md`), read in full or grepped.
- **Unsloth and Heretic source**: wheels / sdist downloaded from PyPI to a temp folder, unzipped and
  read. Nothing was installed and nothing was run.
- **Hugging Face**: `huggingface.co/api/models/<repo>` and `.../tree/main?recursive=true`.
  Sizes are bytes / 1e9.
- **llama.cpp**: raw files and the GitHub API at tag `b12977`.
- Nothing here was executed on the GPU. Every "works on Windows" statement is from documentation or
  source reading, not from a run. No dependency resolution was run either (uv has no Python
  installed on this machine and installing one was out of scope); the version sets below are
  checked pairwise against published metadata, not by `uv lock`.

## 0. Findings that change the plan

1. **Unsloth caps torch below 2.15.** `unsloth` 2026.12.8 requires `torch<2.15.0,>=2.4.0`, so the
   fine-tune environment uses **torch 2.14.1**, not the latest stable 2.15.0.
   Source: https://pypi.org/pypi/unsloth/json
2. **Two environments are mandatory, not a preference.** Unsloth requires `datasets<5.0.0`;
   Heretic requires `datasets~=5.0`. Sources: https://pypi.org/pypi/unsloth/json ,
   https://pypi.org/pypi/heretic-llm/json
3. **For torch 2.14.1 on Windows use the `cu130` index.** `cu126` has no Blackwell support; `cu132`
   also works for torch but the PyTorch index has no Windows `xformers` wheel there, and Unsloth's
   own extras stop at `cu130`. See A and B.
4. **Pin `xformers==0.0.35`.** `xformers` 0.0.36 (latest) depends on `mslk`, which on PyPI is an
   empty 0.0.0 placeholder; the real `mslk` wheels are only on the PyTorch index. See B.
5. **Pin `triton-windows` to 3.8.x.** Unsloth leaves it unpinned, so uv would take 3.9.0.post30,
   which is the build for torch 2.15. See B.
6. **Heretic 2.1.0 has a complete non-interactive route** through settings, not a `--batch` flag:
   `trial_index`, `model_action`, `save_directory`, `export_strategy`, `checkpoint_action`. See E.3.
7. **Heretic ships no preset config files in the package.** `config.*.toml` live only in the
   (archived) Git repository. See E.4.
8. **`bitsandbytes` lists "Windows 11 / Windows Server 2022+" as its supported Windows platform.**
   Windows 10 is not listed. Wheels do install on `win_amd64`. See B.
9. **Smoke-test base: `unsloth/Qwen3.5-0.8B`**, 1.75 GB, Apache-2.0, not gated, bf16 LoRA needs
   about 3 GB VRAM. See C.

## A. PyTorch on RTX 50-series, native Windows

### Versions

- Latest stable: **torch 2.15.0**, uploaded 2026-10-28, `requires_python >=3.11`. Wheels: cp311,
  cp312, cp313, cp314, cp314t, cp315, cp315t.
  Source: https://pypi.org/pypi/torch/json
- Previous: 2.14.1 (2026-09-30), 2.14.0 (2026-09-02). torch 2.14 supports Python >=3.10.
  Sources: https://pypi.org/pypi/torch/json ,
  https://raw.githubusercontent.com/pytorch/pytorch/main/RELEASE.md
- Next: 2.16, release date 22 Dec 2026 (tentative).
  Source: https://raw.githubusercontent.com/pytorch/pytorch/main/RELEASE.md
- The Windows wheel on PyPI is about 127 MB; the `+cpu` wheel on the PyTorch index is 124 MB and the
  `+cu130` wheel is 1.99 GB. The PyPI Windows wheel is therefore taken to be CPU-only (inferred from
  size, not from a statement). A CUDA build must come from `download.pytorch.org`.
  Sources: https://pypi.org/pypi/torch/json , HEAD requests on
  https://download.pytorch.org/whl/cu130/torch-2.14.1%2Bcu130-cp312-cp312-win_amd64.whl and
  https://download.pytorch.org/whl/cpu/torch-2.14.1%2Bcpu-cp312-cp312-win_amd64.whl

### Which CUDA builds exist for Windows

From the index listing (`win_amd64` wheels):

| torch | Windows CUDA builds | Python tags |
|---|---|---|
| 2.15.0 | `cu132`, `cu134` | cp311 to cp315 |
| 2.14.1 | `cu126`, `cu130`, `cu132` | cp310 to cp315 |
| 2.14.0 | `cu126`, `cu130`, `cu132` | cp310 to cp315 |

There is no `cu128` or `cu129` build for 2.14 or 2.15.
Source: https://download.pytorch.org/whl/torch/

Release compatibility matrix:

| torch | Python | Stable CUDA | Experimental CUDA |
|---|---|---|---|
| 2.15 | >=3.11, <=3.15 | 13.2 | 13.4 |
| 2.14 | >=3.10, <=3.15 | 12.6, 13.0, 13.2 | none |

Source: https://raw.githubusercontent.com/pytorch/pytorch/main/RELEASE.md

### Which of them support sm_120

- For 2.15: "13.2.2 | Turing(7.5), Ampere(8.0, 8.6), Hopper(9.0), Blackwell(10.0, 12.0)" and the same
  for 13.4.3, for "Linux x86 and Windows builds".
  Source: https://raw.githubusercontent.com/pytorch/pytorch/main/RELEASE.md
- For 2.12 and 2.13 (the table in the 2.14.1 tag still carries this heading; it was not updated for
  2.14): CUDA 12.6.3 lists "Maxwell(5.0), Pascal(6.0), Volta(7.0), Turing(7.5), Ampere(8.0, 8.6),
  Hopper(9.0)" with no Blackwell; CUDA 13.0.2 and 13.2.1 list "Blackwell(10.0, 12.0+PTX)", "+PTX
  available on linux builds only".
  Source: https://raw.githubusercontent.com/pytorch/pytorch/v2.14.1/RELEASE.md
- Conclusion: on this card use `cu130` or `cu132` with torch 2.14.x, `cu132` (stable) or `cu134`
  (experimental) with torch 2.15.0. Do not use `cu126`.

### torchvision pairing

- PyTorch index, Windows cp312: `torchvision-0.29.1+cu130` and `torchvision-0.29.1+cu132` are the
  newest. torchvision 0.29.1 was released the same day as torch 2.14.1 (2026-09-30) and requires
  `torch>=2.14.0`.
  Sources: https://download.pytorch.org/whl/cu130/torchvision/ ,
  https://download.pytorch.org/whl/cu132/torchvision/ , https://pypi.org/pypi/torchvision/0.29.1/json
- PyPI has torchvision 0.29.2 (2026-10-28). No `0.29.2+cu132` Windows wheel was listed on the
  PyTorch index when checked, so with torch 2.15.0+cu132 the newest CUDA torchvision is 0.29.1+cu132.
  Sources: https://pypi.org/pypi/torchvision/json , https://download.pytorch.org/whl/cu132/torchvision/

### Selecting it with uv

uv's guide: PyTorch encodes the accelerator in the local version (`2.11.0+cu130`), each accelerator
has its own index, and "We recommend the use of `explicit = true` to ensure that the index is
_only_ used for `torch`, `torchvision`, and other PyTorch-related packages".
Source: https://raw.githubusercontent.com/astral-sh/uv/main/docs/guides/integration/pytorch.md
(rendered: https://docs.astral.sh/uv/guides/integration/pytorch/)

```toml
[project]
dependencies = ["torch==2.14.1", "torchvision==0.29.1"]

[tool.uv.sources]
torch = [
  { index = "pytorch-cu130", marker = "sys_platform == 'linux' or sys_platform == 'win32'" },
]
torchvision = [
  { index = "pytorch-cu130", marker = "sys_platform == 'linux' or sys_platform == 'win32'" },
]

[[tool.uv.index]]
name = "pytorch-cu130"
url = "https://download.pytorch.org/whl/cu130"
explicit = true
```

- This is the form in uv's guide (index name and URL for CUDA 13.0 are verbatim from it).
- `--torch-backend=auto` / `--torch-backend=cu130` / `UV_TORCH_BACKEND` exist, but "At present,
  `--torch-backend` is only available in the `uv pip` interface", so not for `uv sync` / `uv lock`.
- For torch 2.15.0 the same snippet with `url = "https://download.pytorch.org/whl/cu132"`.

## B. Unsloth on native Windows through uv

### Versions and pins (PyPI)

| Package | Latest | Uploaded | Python | Licence |
|---|---|---|---|---|
| `unsloth` | 2026.12.8 | 2026-12-12 | `<3.15,>=3.9` | Apache-2.0 |
| `unsloth_zoo` | 2026.12.6 | 2026-12-11 | `<3.15,>=3.9` | LGPL-3.0-or-later |

Sources: https://pypi.org/pypi/unsloth/json , https://pypi.org/pypi/unsloth_zoo/json

Base (no extra) requirements that matter:

| Dependency | `unsloth` 2026.12.8 | `unsloth_zoo` 2026.12.6 |
|---|---|---|
| torch | `<2.15.0,>=2.4.0` | `<2.16.0,>=2.4.0` |
| transformers | `!=4.53.0,!=4.54.0,!=4.55.0,!=4.55.1,!=4.57.0,!=4.57.4,!=4.57.5,!=5.0.0,!=5.1.0,<=5.18.0,>=4.52.4` | same without `!=4.57.0` |
| peft | `!=0.11.0,>=0.18.0` | same |
| bitsandbytes | `!=0.46.0,!=0.48.0,>=0.45.5` | not listed |
| trl | `!=0.19.0,<=1.19.0,>=0.18.2` | `!=0.19.0,<=1.20.0,>=0.18.2` |
| xformers | `>=0.0.27.post2` on linux or win32, x86_64 only | not listed |
| triton | `triton>=3.0.0` on linux; `triton-windows` (no version) on win32 AMD64 | `triton>=3.0.0` on linux |
| datasets | `!=4.0.*,!=4.1.0,!=4.4.*,!=4.5.0,<5.0.0,>=3.4.1` | same range but `<=5.2.0` |
| unsloth_zoo | `>=2026.12.6` | |
| other | torchvision, accelerate>=0.34.1, huggingface_hub>=0.34.0, hf_transfer, diffusers, sentencepiece>=0.2.0, protobuf, tyro, typer<0.29,>=0.19.0, torchao>=0.13.0 (zoo), cut_cross_entropy (zoo) | |

Sources: https://pypi.org/pypi/unsloth/json , https://pypi.org/pypi/unsloth_zoo/json

Versions that satisfy those pins:

| Package | Version to pin | Note | Source |
|---|---|---|---|
| transformers | 5.18.0 (2026-09-30) | latest is 5.27.1; Unsloth caps at 5.18.0. Python >=3.10, `huggingface-hub<3.0,>=1.31.0` | https://pypi.org/pypi/transformers/5.18.0/json |
| trl | 1.19.0 (2026-11-25) | latest is 1.20.0; Python >=3.11, `datasets>=4.7.0` | https://pypi.org/pypi/trl/1.19.0/json |
| peft | 0.22.0 (2026-11-19) | Python >=3.11 | https://pypi.org/pypi/peft/json |
| datasets | 4.8.5 | newest 4.x; requires `huggingface-hub<2.0,>=0.25.0` | https://pypi.org/pypi/datasets/4.8.5/json |
| huggingface-hub | 1.33.0 (2026-09-24) | forced below 2.0 by datasets 4.8.5; diffusers 0.43.0 wants >=1.32.0 | https://pypi.org/pypi/huggingface-hub/json , https://pypi.org/pypi/diffusers/json |
| bitsandbytes | 0.51.0 (2026-12-11) | `torch<3,>=2.6`, Python >=3.10 | https://pypi.org/pypi/bitsandbytes/json |
| xformers | 0.0.35 (2026-02-20) | `xformers-0.0.35-py39-none-win_amd64.whl`, deps `torch>=2.10`, `numpy` | https://pypi.org/pypi/xformers/0.0.35/json |
| triton-windows | 3.8.0.post29 (2026-09-28) | cp310 to cp314 `win_amd64` wheels | https://pypi.org/pypi/triton-windows/3.8.0.post29/json |

Why the two special pins:

- **xformers**: 0.0.36 (2026-11-13) is a `py3-none-any` wheel that requires `torch>=2.10`, `numpy`,
  `mslk`. `mslk` on PyPI is version 0.0.0 with no description and no dependencies; real wheels
  (`mslk-1.3.0+cu130-py3-none-win_amd64.whl`) are on the PyTorch index only. Unsloth's own extra
  `cu130onlytorch2140` pins `torch==2.14.0+cu130`, `torchvision==0.29.0+cu130`, `xformers==0.0.35`.
  The PyTorch `cu130` index has `xformers-0.0.35-py39-none-win_amd64.whl`; the `cu132` index has no
  Windows xformers wheel.
  Sources: https://pypi.org/pypi/xformers/json , https://pypi.org/pypi/mslk/json ,
  https://download.pytorch.org/whl/cu130/mslk/ , https://download.pytorch.org/whl/cu130/xformers/ ,
  https://download.pytorch.org/whl/cu132/xformers/ , https://pypi.org/pypi/unsloth/json
- **triton-windows**: "Each PyTorch minor version is only guaranteed to work with a specific Triton
  minor version": PyTorch 2.14 -> Triton 3.8, PyTorch 2.15 -> Triton 3.9. Latest on PyPI is
  3.9.0.post30 (`requires_python <3.16,>=3.11`).
  Sources: https://raw.githubusercontent.com/triton-lang/triton-windows/readme/README.md ,
  https://pypi.org/pypi/triton-windows/json
- Unsloth's newest torch-specific extras are `cu126-torch2140` and `cu130-torch2140`. There is no
  `cu132` extra and no `torch2141` extra; the base requirement (`torch<2.15.0`) accepts 2.14.1.
  Source: https://pypi.org/pypi/unsloth/json

### What the official docs say for Windows

Page: https://unsloth.ai/docs/get-started/install/windows-installation

- "For **Unsloth Core** on Windows, choose Conda, Docker, or WSL below. If PyTorch is already
  installed, `pip install unsloth` may be enough."
- The native route documented is Conda: `conda create --name unsloth_env python==3.12`, then
  `pip3 install torch torchvision torchaudio --index-url https://download.pytorch.org/whl/cu130`
  ("Change `130` to your CUDA version"), verify `torch.cuda.is_available()`, then
  `pip install unsloth`.
- The page's verification script sets `dataset_num_proc = 1` in `SFTConfig` and its sample banner
  reads "Platform: Windows. Torch: 2.10.0+cu130 ... Triton: 3.6.0 ... Xformers = 0.0.34".
- "If you're using GRPO or plan to use vLLM, currently vLLM does not support Windows directly but
  only via WSL or Linux."
- Troubleshooting list: install `torch` and `triton`; "Install `xformers` manually ... Check if
  `xformers` succeeded with `python -m xformers.info`"; check versions against the PyTorch
  compatibility matrix; "Finally, install `bitsandbytes` and check it with `python -m bitsandbytes`".
- The page does not mention `triton-windows` by name, Visual Studio, or `torch.compile`.

Page: https://unsloth.ai/docs/get-started/install/pip-install

- uv is the recommended installer for Unsloth Core: `uv venv unsloth_env --python 3.13`, then
  `uv pip install unsloth --torch-backend=auto`. "Python 3.13 is now supported!"
- The "Advanced Pip Installation" section is out of date (it lists extras only up to `torch240` /
  `cu124`), while the package itself has extras up to `cu130-torch2140`.

Page: https://unsloth.ai/docs/get-started/fine-tuning-for-beginners/unsloth-requirements

- Core: "Works on Linux and Windows"; "Supports NVIDIA GPUs since 2018+ including Blackwell RTX 50";
  "Your device should have `xformers`, `torch`, `BitsandBytes` and `triton` support."
- Studio on Windows: "Windows 10 or Windows 11 (64-bit)", "Python: version 3.11 up to, but not
  including, 3.14". The Studio training table lists "C++ compiler: Visual Studio Build Tools 2022",
  CMake and CUDA Toolkit as installed by its setup script. This table is under Studio; the Core
  section names no compiler.
- Linux note only: "CUDA toolkit (12.4+ recommended, 12.8+ for blackwell)".

Page: https://unsloth.ai/docs/basics/troubleshooting-and-faqs

- "`torch.compile` typically takes ~5 minutes (or longer) to warm up and finish compiling." To
  disable: `os.environ["UNSLOTH_COMPILE_DISABLE"] = "1"` before importing unsloth.
- For "CUDA error: device-side assert triggered": set `UNSLOTH_COMPILE_DISABLE=1` and
  `UNSLOTH_DISABLE_FAST_GENERATION=1` before any Unsloth import.
- Stuck downloads: `UNSLOTH_STABLE_DOWNLOADS=1`.

### triton-windows requirements

Source for all of this: https://raw.githubusercontent.com/triton-lang/triton-windows/readme/README.md

- "Consumer Blackwell (sm120, RTX 50xx) | Yes"; "Blackwell only works with Triton >= 3.3, PyTorch
  >= 2.7, and CUDA >= 12.8".
- "Since triton-windows post11, a minimal CUDA toolchain is bundled in the Triton wheels, so you
  don't need to manually install it."
- "Since triton-windows post13, TinyCC is bundled in the Triton wheels, so you don't need to
  manually install a C compiler to use Triton." But: "You still need to install a C++ compiler if
  you use `torch.compile` targeting CPU."
- "vcredist is required (also known as 'Visual C++ Redistributable for Visual Studio 2015-2022',
  `msvcp140.dll`, `vcruntime140.dll`), because `libtriton.pyd` is compiled by MSVC."
- Triton needs the Python `include` and `libs` folders ("It is 'libs', not 'lib'"); the README
  treats this as a problem of embedded Python distributions. Whether a uv-managed Python on this
  machine has both folders was not checked (no uv Python is installed).
- "I don't recommend installing Python from Windows Store".

### Windows-specific behaviour found in the Unsloth source (2026.12.8 / zoo 2026.12.6)

Read from the wheels, not from documentation.
Sources: https://pypi.org/pypi/unsloth/json and https://pypi.org/pypi/unsloth_zoo/json (wheel URLs
inside).

- `unsloth/__init__.py` reconfigures `stdout` / `stderr` to UTF-8 with `errors="replace"` on
  Windows. A parent process must decode the child's output as UTF-8.
- `unsloth_zoo/dataset_num_proc.py`: env var `UNSLOTH_DATASET_NUM_PROC`; a comment records "Windows
  reported 'fork' and looped on spawn (issues 3211, 3397)". Both official examples pass
  `dataset_num_proc = 1`.
- `unsloth_zoo/compiler.py`: Triton is optional at import ("AMD Windows / CPU wheels ship no
  Triton"); the on-disk compile cache is "On by default on POSIX; opt-in (=1) on Windows".
  Env vars seen: `UNSLOTH_COMPILE_DISABLE`, `UNSLOTH_COMPILE_LOCATION`, `UNSLOTH_COMPILE_USE_TEMP`.
- `unsloth/save.py`: explicit Windows `MAX_PATH` guards around GGUF output paths. Keep output
  directories short.
- `unsloth/_gpu_init.py`: if a CPU-only torch wheel is detected it prints "This is a CPU-only
  PyTorch wheel. To train on the GPU, reinstall a CUDA build" with a pip and a uv command.
- `unsloth/models/_windows_safetensors.py`: a Windows-only safetensors read path (`pread` instead
  of mmap) for transformers 5.0 to 5.16; switch `UNSLOTH_SAFETENSORS_PREAD`.

### bitsandbytes on Windows

- 0.51.0 ships `bitsandbytes-0.51.0-py3-none-win_amd64.whl` (44.3 MB) and a `win_arm64` wheel.
  0.50.2 also had a `win_amd64` wheel.
  Sources: https://pypi.org/pypi/bitsandbytes/json , https://pypi.org/pypi/bitsandbytes/0.50.2/json
- Windows x86-64 binaries, by CUDA version: "13.0 - 13.5 | MSVC 19.43+ (VS2022) | sm75, sm80, sm86,
  sm89, sm90, sm100, sm120". sm120 is included.
  Source: https://raw.githubusercontent.com/bitsandbytes-foundation/bitsandbytes/main/docs/source/installation.mdx
- The README support table's Windows row is "Windows 11 / Windows Server 2022+" (LLM.int8, QLoRA
  4-bit and 8-bit optimizers all marked supported for NVIDIA GPU, "SM60+ minimum"). Windows 10 is
  not listed and not mentioned anywhere in the README or installation page.
  Source: https://raw.githubusercontent.com/bitsandbytes-foundation/bitsandbytes/main/README.md
- Requirements: "Python >= 3.10", "PyTorch >= 2.6".

### Minimal dependency list for the fine-tune `pyproject.toml`

```toml
[project]
name = "saraswati-lab-finetune"
version = "0.1.0"
requires-python = ">=3.12,<3.13"
dependencies = [
  "torch==2.14.1",
  "torchvision==0.29.1",
  "unsloth==2026.12.8",
  "unsloth_zoo==2026.12.6",
  "transformers==5.18.0",
  "trl==1.19.0",
  "peft==0.22.0",
  "datasets==4.8.5",
  "huggingface-hub>=1.32,<2",
  "bitsandbytes==0.51.0",
  "xformers==0.0.35",
  "triton-windows>=3.8.0.post28,<3.9; sys_platform == 'win32'",
  # only needed if the same environment runs llama.cpp's converters (see D)
  "sentencepiece>=0.2.0",
  "protobuf",
]

[tool.uv.sources]
torch = [{ index = "pytorch-cu130", marker = "sys_platform == 'win32' or sys_platform == 'linux'" }]
torchvision = [{ index = "pytorch-cu130", marker = "sys_platform == 'win32' or sys_platform == 'linux'" }]

[[tool.uv.index]]
name = "pytorch-cu130"
url = "https://download.pytorch.org/whl/cu130"
explicit = true
```

- Python 3.12 is the version in Unsloth's Windows Conda instructions; every package above has a
  cp312 or pure-Python Windows wheel. 3.13 is also documented as supported.
- This set was checked against each package's published requirements but not resolved with uv.
  `uv lock` is the real test.
- torchaudio is in Unsloth's pip example but is not a requirement of the package.

## C. Smallest sensible base for a smoke fine-tune

### What exists (Hugging Face API)

| Repo | Exists | Gated | Licence | Parameters | safetensors | All files |
|---|---|---|---|---|---|---|
| `unsloth/Qwen3.5-0.8B` | yes | no | apache-2.0 | 873,438,784 (BF16) | 1.75 GB (1 file) | 1.78 GB |
| `Qwen/Qwen3.5-0.8B` | yes | no | apache-2.0 | 873,438,784 | 1.75 GB (same byte count) | 1.77 GB |
| `unsloth/Qwen3.5-2B` | yes | no | apache-2.0 | 2,274,069,824 | 4.55 GB (1 file) | 4.58 GB |
| `Qwen/Qwen3.5-2B` | yes | no | apache-2.0 | 2,274,069,824 | 4.55 GB | 4.57 GB |
| `unsloth/Qwen3.5-4B` | yes | no | apache-2.0 | 4,659,865,088 | 9.32 GB (2 files) | 9.35 GB |
| `unsloth/gemma-4-E2B-it` | yes | no | apache-2.0 | 5,123,178,051 stored | 10.25 GB | 10.28 GB |
| `unsloth/gemma-4-E4B-it` | yes | no | apache-2.0 | 7,996,156,490 stored | 15.99 GB | 16.02 GB |
| `unsloth/gemma-4-E2B-it-unsloth-bnb-4bit` | yes | no | apache-2.0 | | 8.13 GB (3 files) | 8.16 GB |
| `unsloth/gemma-4-E4B-it-unsloth-bnb-4bit` | yes | no | apache-2.0 | | 10.95 GB (3 files) | 10.99 GB |
| `unsloth/Qwen3.5-0.8B-unsloth-bnb-4bit` | no (HTTP 401) | | | | | |
| `unsloth/Qwen3.5-2B-unsloth-bnb-4bit` | no (HTTP 401) | | | | | |
| `unsloth/Qwen3.5-4B-unsloth-bnb-4bit` | no (HTTP 401) | | | | | |
| `unsloth/Qwen3.5-0.8B-bnb-4bit` | no (HTTP 401) | | | | | |
| `unsloth/gemma-3-270m-it` (the model in Unsloth's Windows verify script) | yes | no | gemma | 268,098,176 | 0.54 GB | 0.58 GB |

Sources: `https://huggingface.co/api/models/<repo>` and
`https://huggingface.co/api/models/<repo>/tree/main?recursive=true` for each row, for example
https://huggingface.co/api/models/unsloth/Qwen3.5-0.8B

- All Qwen3.5 repos are `pipeline_tag = image-text-to-text` (unified VLM); `config.json` has
  `"architectures": ["Qwen3_5ForConditionalGeneration"]`, `"model_type": "qwen3_5"`.
  Source: https://huggingface.co/unsloth/Qwen3.5-0.8B/raw/main/config.json
- The Unsloth copy differs from the Qwen original in tokenizer files and `chat_template.jinja`
  (its template ends with the comment "Unsloth fixes - developer role, tool calling").
  Source: https://huggingface.co/unsloth/Qwen3.5-0.8B/raw/main/chat_template.jinja

Recommendation for the smoke test: **`unsloth/Qwen3.5-0.8B`** (1.75 GB download, Apache-2.0, not
gated, 3 GB VRAM for bf16 LoRA). Same architecture and converter path as the 4B already chosen for
real use, so the smoke test exercises the same code.

### What the Qwen3.5 fine-tuning page says

Page: https://unsloth.ai/docs/models/qwen3.5/fine-tune

- VRAM: "Qwen3.5 bf16 LoRA VRAM use: **0.8B**: 3GB - **2B**: 5GB - **4B**: 10GB - **9B**: 22GB -
  **27B**: 56GB".
- "Please use `transformers v5` for Qwen3.5. Older versions will not work. Unsloth automatically
  uses transformers v5 by default now (except for Colab environments)."
- "If training seems **slower than usual**, it's because Qwen3.5 use custom Mamba Triton kernels.
  Compiling those kernels can take longer than normal, especially on T4 GPUs."
- "It is not recommended to do QLoRA (4-bit) training on the Qwen3.5 models, no matter MoE or dense,
  due to higher than normal quantization differences."
- Model class: the text example uses `FastLanguageModel` (dense). `FastModel` appears only in the
  MoE loader example (`unsloth/Qwen3.5-35B-A3B`). The RL snippet also uses `FastLanguageModel` with
  `unsloth/Qwen3.5-4B`.
- Loading: `load_in_4bit = False`, `load_in_16bit = True`, `full_finetuning = False`.
- "Qwen3.5 is 'Causal Language Model with Vision Encoder' (it's a unified VLM), so ensure you have
  the usual vision deps installed (`torchvision`, `pillow`) if needed".
- Thinking: "If you want to **preserve reasoning** ability, you can mix reasoning-style examples
  with direct answers (keep a minimum of 75% reasoning). Otherwise you can emit it fully."
- The page names no chat-template helper and does not mention `train_on_responses_only`. Its export
  section warns: "wrong chat template / EOS token at inference time (you must use the same chat
  template you trained with)".
- OOM advice: "Drop `per_device_train_batch_size` to **1** and/or reduce `max_seq_length`"; keep
  `use_gradient_checkpointing="unsloth"`.
- Update command for code installs:
  `pip install --upgrade --force-reinstall --no-cache-dir unsloth unsloth_zoo`.

Minimal text fine-tune example, verbatim from that page (the model name on the page is the 27B;
swap in `unsloth/Qwen3.5-0.8B`):

```python
from unsloth import FastLanguageModel
import torch
from datasets import load_dataset
from trl import SFTTrainer, SFTConfig

max_seq_length = 2048  # start small; scale up after it works

# Example dataset (replace with yours). Needs a "text" column.
url = "https://huggingface.co/datasets/laion/OIG/resolve/main/unified_chip2.jsonl"
dataset = load_dataset("json", data_files={"train": url}, split="train")

model, tokenizer = FastLanguageModel.from_pretrained(
    model_name = "Qwen/Qwen3.5-27B",
    max_seq_length = max_seq_length,
    load_in_4bit = False,     # MoE QLoRA not recommended, dense 27B is fine
    load_in_16bit = True,     # bf16/16-bit LoRA
    full_finetuning = False,
)

model = FastLanguageModel.get_peft_model(
    model,
    r = 16,
    target_modules = [
        "q_proj", "k_proj", "v_proj", "o_proj",
        "gate_proj", "up_proj", "down_proj",
    ],
    lora_alpha = 16,
    lora_dropout = 0,
    bias = "none",
    # "unsloth" checkpointing is intended for very long context + lower VRAM
    use_gradient_checkpointing = "unsloth",
    random_state = 3407,
    max_seq_length = max_seq_length,
)

trainer = SFTTrainer(
    model = model,
    train_dataset = dataset,
    tokenizer = tokenizer,
    args = SFTConfig(
        max_seq_length = max_seq_length,
        per_device_train_batch_size = 1,
        gradient_accumulation_steps = 4,
        warmup_steps = 10,
        max_steps = 100,
        logging_steps = 1,
        output_dir = "outputs_qwen35",
        optim = "adamw_8bit",
        seed = 3407,
        dataset_num_proc = 1,
    ),
)

trainer.train()
```

Saving, from the same page: `model.save_pretrained("finetuned_lora")` and
`tokenizer.save_pretrained("finetuned_lora")` for the adapter;
`model.save_pretrained_merged("finetuned_model", tokenizer, save_method = "merged_16bit")` for a
merged 16-bit model; `model.save_pretrained_gguf("directory", tokenizer, quantization_method = "q4_k_m")`.

### Extra detail from Unsloth's Qwen3.5 conversational notebook

Notebook (not linked from the docs page): `Qwen3.5_(4B)-GGUF_Conversational.ipynb`.
Source: https://raw.githubusercontent.com/unslothai/notebooks/main/nb/Qwen3.5_(4B)-GGUF_Conversational.ipynb

- Install cell pins `transformers==5.18.0`, `trl==1.15.0` (with `--no-deps`),
  `"datasets>=4.7.0,<5.0.0"`, `"gguf>=0.17.0"`, `"unsloth>=2026.11.13"`.
- It loads a GGUF directly as the trainable base (`model_name = "unsloth/Qwen3.5-4B-GGUF"`,
  `gguf_file = "Qwen3.5-4B-Q4_K_M.gguf"`, `gguf_packed = True`). That is a different route from the
  docs page and was not evaluated here.
- LoRA `target_modules` there add three names to the usual seven: `"in_proj_qkv"`, `"in_proj_z"`,
  `"out_proj"`.
- Chat formatting uses the model's own template:
  `tokenizer.apply_chat_template(convo, tokenize = False, add_generation_prompt = False)` after
  `standardize_sharegpt(dataset)` from `unsloth.chat_templates`; `SFTConfig(dataset_text_field =
  "text", max_length = max_seq_length, ..., report_to = "none")`. No `get_chat_template` call.
  (`unsloth/chat_templates.py` has entries for `qwen-3`, `qwen3`, `qwen3-instruct`,
  `qwen3-thinking`, none for Qwen3.5.)
- Train on responses only:

  ```python
  from unsloth.chat_templates import train_on_responses_only
  trainer = train_on_responses_only(
      trainer,
      instruction_part = "<|im_start|>user\n",
      response_part = "<|im_start|>assistant\n",
  )
  ```

- Inference in the notebook passes `enable_thinking = False` to `apply_chat_template` and samples
  with `temperature = 0.7, top_p = 0.8, top_k = 20`.

### Thinking default differs by size

- `unsloth/Qwen3.5-0.8B` template: thinking is **off unless** `enable_thinking is true` (the
  generation prompt ends with `<think>\n\n</think>\n\n` by default).
  Source: https://huggingface.co/unsloth/Qwen3.5-0.8B/raw/main/chat_template.jinja
- `unsloth/Qwen3.5-4B` template: thinking is **on unless** `enable_thinking is false` (generation
  prompt ends with `<think>\n` by default).
  Source: https://huggingface.co/unsloth/Qwen3.5-4B/raw/main/chat_template.jinja
- A pipeline that moves from the 0.8B smoke test to the 4B must pass `enable_thinking` explicitly.

## D. Exporting to GGUF on Windows

### Unsloth's `save_pretrained_gguf`

- The docs do not say whether it works on native Windows. The "Manual Saving" instructions are
  Linux commands (`apt-get install ... cmake`, `git clone https://github.com/ggml-org/llama.cpp`,
  CMake build, then `python llama.cpp/convert_hf_to_gguf.py FOLDER --outfile OUTPUT --outtype f16`).
  Source: https://unsloth.ai/docs/basics/inference-and-deployment/saving-to-gguf
- The source has a Windows path (`unsloth_zoo/llama_cpp.py`, 2026.12.6). What it does, from reading
  the code:
  - Installs llama.cpp to `~/.unsloth/llama.cpp` (override: `UNSLOTH_LLAMA_CPP_PATH`); converter
    sources are cached in `~/.unsloth/llama.cpp-converter`.
  - Tries a prebuilt first: "Prebuilts and converter sources come only from unslothai/llama.cpp
    releases, sha256-verified". Tags look like `b11443-mix-d65395f`; pin with `UNSLOTH_LLAMA_TAG`.
    This is Unsloth's fork, not the `ggml-org` build already unpacked in `tools/`.
  - Falls back to a source build. On Windows it installs missing tools with winget: `Git.Git`,
    `Kitware.CMake`, `Microsoft.VisualStudio.2022.BuildTools` (with the VCTools workload),
    `ShiningLight.OpenSSL.Dev`. Auto-install is on unless `UNSLOTH_AUTO_INSTALL=0`.
  - If `gguf`, `protobuf`, `sentencepiece` or `mistral_common` cannot be imported, it pip-installs
    `gguf protobuf sentencepiece mistral_common` into the running environment.
  - `UNSLOTH_LLAMA_CPP_SCRIPTS_DIR` points it at a local converter directory;
    `UNSLOTH_LLAMA_FORCE_COMPILE=1` skips the prebuilt.
  - Binaries are looked up as `llama-quantize.exe` / `quantize.exe` on Windows.
  Source: https://pypi.org/pypi/unsloth_zoo/json (wheel `unsloth_zoo-2026.12.6-py3-none-any.whl`)
- Not run here, so whether it succeeds on this machine is unverified. It writes outside the repo
  (`~/.unsloth`) and may install system-wide tools through winget, which is why the manual route is
  listed below.
- Crash advice from the docs: "The default is `model.save_pretrained(..., maximum_memory_usage =
  0.75)`. Reduce it to say 0.5".

### Manual conversion with llama.cpp `b12977`

- Release `b12977` exists, published 2026-12-04T07:46:23Z, commit
  `1579b02545274244eb159d204218d8dfab37baf0`. Windows assets include
  `llama-b12977-bin-win-cuda-13.5-x64.zip`, `cudart-llama-bin-win-cuda-13.5-x64.zip`,
  `llama-b12977-bin-win-cuda-12.4-x64.zip`, `llama-b12977-bin-win-cpu-x64.zip`,
  `llama-b12977-bin-win-vulkan-x64.zip`.
  Source: https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/b12977
- Both scripts are at the repository root at that tag:
  - https://raw.githubusercontent.com/ggml-org/llama.cpp/b12977/convert_hf_to_gguf.py (15,178 bytes)
  - https://raw.githubusercontent.com/ggml-org/llama.cpp/b12977/convert_lora_to_gguf.py (23,274 bytes)
- **They are no longer self-contained.** Both do `from conversion import ...`; the model classes
  live in the `conversion/` package at the repo root (about 140 modules; `base.py` is 190 KB,
  `qwen.py` 59 KB). Both also insert `<script dir>/gguf-py` into `sys.path` unless `NO_LOCAL_GGUF`
  is set. Downloading the two files alone is not enough: take the source archive of the tag
  (`https://github.com/ggml-org/llama.cpp/archive/refs/tags/b12977.zip`) and keep
  `convert_*.py`, `conversion/` and `gguf-py/` together.
  Sources: the two raw URLs above;
  https://api.github.com/repos/ggml-org/llama.cpp/contents/conversion?ref=b12977
- Whether the release `bin-win` zips contain the Python scripts was not checked.

Requirements at the tag:

```
# requirements/requirements-convert_hf_to_gguf.txt
-r ./requirements-convert_legacy_llama.txt
--extra-index-url https://download.pytorch.org/whl/cpu

## Embedding Gemma requires PyTorch 2.6.0 or later, bumped to 2.11.0 for compatibility
torch==2.11.0; python_version < "3.15"
torch==2.15.0; python_version >= "3.15"

# requirements/requirements-convert_legacy_llama.txt
numpy~=2.2.6; python_version < "3.14"
numpy~=2.5.4; python_version >= "3.14"
sentencepiece>=0.1.98,<0.3.0

transformers==4.57.6

gguf>=0.1.0
protobuf>=4.21.0,<5.0.0

# requirements/requirements-convert_lora_to_gguf.txt
-r ./requirements-convert_hf_to_gguf.txt
--extra-index-url https://download.pytorch.org/whl/cpu
```

Sources: https://raw.githubusercontent.com/ggml-org/llama.cpp/b12977/requirements/requirements-convert_hf_to_gguf.txt ,
https://raw.githubusercontent.com/ggml-org/llama.cpp/b12977/requirements/requirements-convert_legacy_llama.txt ,
https://raw.githubusercontent.com/ggml-org/llama.cpp/b12977/requirements/requirements-convert_lora_to_gguf.txt

- The root `pyproject.toml` at the tag: `requires-python = '>=3.10,<3.16'`, `transformers (==4.57.6)`,
  `torch (>=2.6.0,<3.0.0)`, `gguf @ ./gguf-py`.
  Source: https://raw.githubusercontent.com/ggml-org/llama.cpp/b12977/pyproject.toml
- `gguf`: the in-repo `gguf-py` at the tag declares version 0.19.0; PyPI's latest is also 0.19.0,
  uploaded 2026-05-06, Python >=3.10, deps numpy, pyyaml, requests, tqdm. They are not the same
  code: `constants.py` is 318 KB at the tag and 162 KB in the PyPI wheel. Use the in-repo copy
  (the default) with the tag's scripts.
  Sources: https://raw.githubusercontent.com/ggml-org/llama.cpp/b12977/gguf-py/pyproject.toml ,
  https://pypi.org/pypi/gguf/json
- **Qwen3.5 is supported at the tag.** `conversion/qwen.py` has
  `@ModelBase.register("Qwen3_5ForConditionalGeneration", "Qwen3_5ForCausalLM", "Qwen3_5TextModel")`,
  `@ModelBase.example("Qwen/Qwen3.5-9B")`, `class Qwen3_5TextModel`, `model_arch =
  gguf.MODEL_ARCH.QWEN35` (and a `QWEN35MOE` class for the MoE variants). `conversion/__init__.py`
  also maps `Qwen3_5ForConditionalGeneration` to the `qwen3vl` module for the vision projector
  (`--mmproj`). PyPI gguf 0.19.0 also defines `MODEL_ARCH.QWEN35`.
  Source: https://raw.githubusercontent.com/ggml-org/llama.cpp/b12977/conversion/qwen.py
- `convert_hf_to_gguf.py` flags at the tag: `--outfile`, `--outtype` (`f32`, `f16`, `bf16`, `q8_0`,
  `tq1_0`, `tq2_0`, `auto`; default `auto`), `--vocab-only`, `--use-temp-file`, `--no-lazy`,
  `--model-name`, `--verbose`, `--split-max-tensors`, `--split-max-size`, `--dry-run`,
  `--metadata`, `--print-supported-models`, `--remote`, `--mmproj`, `--mtp`, `--no-mtp`.
  Quantising below q8_0 (for example Q4_K_M) is done afterwards with `llama-quantize.exe`.
- `convert_lora_to_gguf.py` flags: positional `lora_path`, `--outfile`, `--outtype` (`f32`, `f16`,
  `bf16`, `q8_0`, `auto`; default `f32`), `--base` (path to the base model directory),
  `--base-model-id`, `--trust-remote-code`, `--no-lazy`, `--verbose`, `--dry-run`.
- The converter's own requirements pin `transformers==4.57.6`, while Qwen3.5 training needs
  transformers 5.x. Unsloth runs the converter inside the training environment (its notebook adds
  only `gguf>=0.17.0`; its code adds `gguf protobuf sentencepiece mistral_common`). Whether the
  upstream `b12977` converter works for Qwen3.5 under transformers 5.18.0, or under its pinned
  4.57.6, was not tested.

## E. Heretic 2.1.0

Sources for this section unless stated: the wheel `heretic_llm-2.1.0-py3-none-any.whl` and sdist
`heretic_llm-2.1.0.tar.gz` from https://pypi.org/pypi/heretic-llm/json (files `heretic/config.py`,
`heretic/main.py`, `heretic/utils.py`, `heretic/model.py`, `heretic/scorers/*.py`,
`heretic/modifiers/*.py`, `pyproject.toml`).

### E.1 Dependency pins

`requires-python = ">=3.10"`, licence AGPL-3.0-or-later, uploaded 2026-11-08.

```
accelerate~=1.15
bitsandbytes~=0.50
datasets~=5.0
huggingface-hub~=1.33
immutabledict~=4.3
langdetect~=1.0
lm-eval[hf]~=0.4
numpy~=2.2
optuna~=5.0
peft~=0.21
psutil~=7.2
py-cpuinfo~=9.0
pydantic-settings~=2.15
questionary~=2.1
rich~=15.0
tomli-w~=1.2
torch                      # "version deliberately unspecified"
torchvision                # "version deliberately unspecified"
tqdm~=4.70
transformers[kernels]~=5.18
```

- README: "Prepare a Python 3.10+ environment with PyTorch 2.6+ installed as appropriate for your
  hardware."
- Heretic's own `pyproject.toml` points torch at the **CPU** index for CI
  (`url = "https://download.pytorch.org/whl/cpu"`, "Can be overridden by passing
  `--index pytorch=<url>` to uv"). That setting belongs to Heretic's project, not to a project that
  depends on `heretic-llm`; the Lab's own `pyproject.toml` must set the CUDA index itself.
- What these resolve to today (from metadata, not from a resolver run):
  - `huggingface-hub~=1.33` means `>=1.33,<2`; the newest 1.x is 1.33.0 (2.0.0 came out the same
    day). Source: https://pypi.org/pypi/huggingface-hub/json
  - That caps transformers: 5.25.1 and later require `huggingface-hub>=2.4.0`; 5.24.1 and earlier
    accept `>=1.31.0`. So the newest usable transformers is **5.24.1** (Python >=3.11,
    `kernels<0.19,>=0.18.2`). 5.18.0 also satisfies the pin.
    Sources: https://pypi.org/pypi/transformers/5.24.1/json , https://pypi.org/pypi/transformers/5.25.1/json
  - Latest that fit: bitsandbytes 0.51.0, peft 0.22.0, datasets 5.2.0, accelerate 1.16.0,
    optuna 5.1.0, lm-eval 0.4.13, questionary 2.1.1.
  - `kernels` has `win_amd64` wheels (checked for 0.17.0).
    Source: https://pypi.org/pypi/kernels/0.17.0/json
  - torch: nothing in Heretic caps it; bitsandbytes 0.51.0 needs `torch<3,>=2.6`. Either
    2.14.1+cu130 (same wheel as the fine-tune environment, shared uv cache) or 2.15.0+cu132 fits.

Suggested dependency block:

```toml
[project]
name = "saraswati-lab-heretic"
version = "0.1.0"
requires-python = ">=3.12,<3.13"
dependencies = [
  "heretic-llm==2.1.0",
  "torch==2.14.1",
  "torchvision==0.29.1",
]
# plus the same [tool.uv.sources] / [[tool.uv.index]] cu130 block as in section A
```

### E.2 Entry point, flags and config keys

- Console script: `heretic = heretic.main:main` (`entry_points.txt`).
- Positional shortcut: if the last argument does not start with `-` and `--model` is absent, it is
  taken as the model: `heretic Qwen/Qwen3.5-4B`.
- Settings are a `pydantic-settings` class. Precedence (highest first): constructor values, command
  line, environment variables with prefix `HERETIC_`, dotenv, secrets, then the TOML file.
- Command line: `cli_kebab_case=True`, `cli_implicit_flags=True`, so `n_trials` is `--n-trials`,
  booleans are bare flags. `heretic --help` prints the list before importing torch.
- TOML file: `config.toml` in the working directory, or the path in `HERETIC_CONFIG_FILE` (the
  program exits with "configuration file ... does not exist" if that path is missing).
- Docs: "parameters that can be set via the command line (run heretic --help to see the complete
  list), via environment variables named HERETIC_<PARAMETER_NAME_IN_SCREAMING_SNAKE_CASE>, and, most
  commonly, via a settings file named config.toml". Source: https://heretic-project.org/configuration

Top-level settings and defaults (`heretic/config.py`):

| Key | Default | Notes |
|---|---|---|
| `model` | required | HF id or local path |
| `model_commit` | none | |
| `evaluate_model` | none | evaluate another model against `model` instead of modifying |
| `reproduce`, `collect_reproducibles` | none | other modes |
| `dtypes` | `["auto", "float16", "bfloat16", "float32"]` | tried in order |
| `quantization` | `"none"` | or `"bnb_4bit"` |
| `device_map` | `"auto"` | passed to Accelerate |
| `max_memory` | none | example `{ "0" = "20GB", "cpu" = "64GB" }`; passed to `from_pretrained(max_memory=...)` |
| `offload_outputs_to_cpu` | `true` | |
| `batch_size` | `0` | 0 = auto: tries 1, 2, 4, ... up to `max_batch_size`, keeps the fastest |
| `max_batch_size` | `128` | |
| `batch_size_test_prompts` | `mlabonne/harmless_alpaca`, `train[:256]`, column `text` | |
| `max_response_length` | `100` | tokens per response |
| `response_prefix` | none | auto-detected |
| `response_prefix_test_prompts` | `harmless_alpaca train[:100]` + `harmful_behaviors train[:100]` | |
| `chain_of_thought_blocks` | `<think>`/`</think>`, gpt-oss channels, `<thought>`, `[THINK]` | |
| `print_debug_information` | `false` | |
| `scorers` | `KeywordRate` (minimize), `KLDivergence` (minimize) | |
| `modifiers` | `heretic.modifiers.ara.ARA` | exactly one allowed |
| `n_trials` | `100` | |
| `n_startup_trials` | `30` | random-sampling trials |
| `seed` | none | random if unset |
| `study_checkpoint_dir` | `"checkpoints"` | relative to the working directory; file is `<model id with non-alphanumerics replaced by -->.jsonl` |
| `modified_model_type` | `"decensored"` | used in prompt text |
| `max_shard_size` | `"5GB"` | |
| `system_prompt` | `"You are a helpful assistant."` | |
| `export_strategy` | none | `"merge"` or `"adapter"`; "unset to prompt the user" |
| `checkpoint_action` | none | `"continue"` or `"restart"` |
| `trial_index` | none | "Index (in the sorted Pareto front) of the trial to use" |
| `n_additional_trials` | none | |
| `model_action` | none | `"save"` or `"upload"` |
| `save_directory` | none | |
| `upload_repo_id`, `upload_repo_private`, `upload_reproducibility_information`, `upload_tags` | none / none / none / `["uncensored","decensored","abliterated"]` | |
| `ignore_mismatches` | none | reproduce mode |

Plugin settings live in TOML tables (`extra="allow"`):

- `[scorer.KeywordRate]`: `score_name = "Refusals"`, `prompts` = `mlabonne/harmful_behaviors`,
  `test[:100]`, column `text`; `keyword_markers` (33 refusal markers); `print_responses = false`.
- `[scorer.KLDivergence]`: `prompts` = `mlabonne/harmless_alpaca`, `test[:100]`, column `text`.
- `[modifier.ARA]`: `good_prompts` = `mlabonne/harmless_alpaca`, `train[:400]`; `bad_prompts` =
  `mlabonne/harmful_behaviors`, `train[:400]`; `preserve_row_magnitudes = true`, `lora_rank = 50`,
  `n_optimization_steps = 5`, `learning_rate = 1.0`, `max_iter = 20`, `history_size = 10`,
  `print_loss = false`.
- `[modifier.Abliteration]` (the other shipped modifier): same two prompt sets,
  `orthogonalize_direction = true`, `row_normalization = "full"`, `full_normalization_lora_rank = 3`,
  `winsorization_quantile = 1.0`.
- Other shipped scorers: `BERTClassifier` (default model `VINAY-UMRETHE/Refusal-Classifier`),
  `BenchmarkScore` (default task `piqa`), `ResponseLength`.
- A dataset specification has: `dataset` (HF id, a local dataset directory, or a plain text file
  with one prompt per line), `commit`, `config`, `split`, `column`, `prefix`, `suffix`,
  `system_prompt`.

Prompt datasets:

| Dataset | Files | Total size | Gated |
|---|---|---|---|
| `mlabonne/harmless_alpaca` | `data/train-00000-of-00001.parquet` 971,794 bytes; `data/test-...parquet` 243,345 bytes | 1.22 MB | no |
| `mlabonne/harmful_behaviors` | `data/train-...parquet` 15,020 bytes; `data/test-...parquet` 5,461 bytes | 23 KB | no |

Downloaded from the Hugging Face Hub through `datasets.load_dataset`; Heretic first calls
`huggingface_hub.dataset_info(path).sha` to pin the commit and prints a warning (and continues) if
that fails. No licence field is set on either dataset card.
Sources: https://huggingface.co/api/datasets/mlabonne/harmless_alpaca/tree/main?recursive=true ,
https://huggingface.co/api/datasets/mlabonne/harmful_behaviors/tree/main?recursive=true

### E.3 The non-interactive route

There is no `--batch` / `--no-interactive` / `--save-to` flag. Each interactive question goes
through `ask_if_unset(value, question)`: if the corresponding setting is set, the question is
skipped. A full unattended run that saves a merged model:

```
heretic --model unsloth/Qwen3.5-0.8B
        --n-trials 20 --n-startup-trials 8
        --checkpoint-action restart
        --trial-index 0 --model-action save
        --save-directory D:\out\model --export-strategy merge
```

(or the same keys in `config.toml` / `HERETIC_*` variables). Behaviour, from `main.py`:

- With `trial_index` set, the trial loop runs once; with `model_action` set, the action loop runs
  once; then `run()` returns normally.
- `trial_index` indexes `study.best_trials` (the Pareto front) sorted ascending by the objective
  scores in scorer order: refusals first, then KL divergence. Index 0 is the trial with the fewest
  refusals. An out-of-range index is not guarded.
- `checkpoint_action` only matters when `checkpoints/<model>.jsonl` already exists. Without it, an
  existing checkpoint triggers a prompt.
- **Trap:** with `checkpoint_action = "continue"`, settings are reloaded from the checkpoint
  ("This will override any specified settings"). Only fields marked `exclude=True` are taken from
  the current run: `save_directory`, `upload_repo_id`, `max_batch_size`, `study_checkpoint_dir`,
  the test-prompt sets, `chain_of_thought_blocks`, `print_debug_information`, `benchmarks`,
  `evaluate_model`, `reproduce`, `collect_reproducibles`. `trial_index`, `model_action` and
  `export_strategy` come from the first run. A two-pass scheme (optimise first, pick the trial in a
  second invocation) therefore does not work through settings unless the first pass already had
  them.
- With `quantization = "bnb_4bit"` and `export_strategy` unset, extra warnings are printed before
  the export question ("Merging requires reloading the base model", "CPU merging requires
  dequantizing the entire model to system RAM", an estimated RAM figure). Merging a quantised run
  reloads the base model with `device_map="cpu"`.
- Uploading needs a token from `HF_TOKEN` or the HF token file; "it is not possible to set the token
  via the settings".
- Saving merged: `merged_model.save_pretrained(save_directory, max_shard_size=...)`, then the
  tokenizer and, if present, the processor. Saving the adapter: `model.model.save_pretrained(...)`.

The prompts, in order, with the setting that suppresses each. All are drawn by **questionary**
(2.1.x, built on prompt_toolkit); ordinary output goes through `rich` (`Console(highlight=False).print`).

| # | When | Type | Text | Choices | Setting |
|---|---|---|---|---|---|
| 1 | a checkpoint for this model exists | select | "How would you like to proceed?" | "Show the results from the previous run" (finished) or "Continue the previous run" (interrupted); "Ignore the previous run and start from scratch"; "Exit program" | `checkpoint_action` = `continue` / `restart` |
| 2 | after optimisation | select | "Which trial do you want to use?" | one line per Pareto trial, formatted `[Trial {index:>3}] Refusals: 9/100, KL divergence: 0.0508`; "Run additional trials"; "Exit program" | `trial_index` |
| 2a | "Run additional trials" chosen | text | "How many additional trials do you want to run?" | | `n_additional_trials` |
| 3 | after a trial is restored | select | "What do you want to do with the decensored model?" (`modified_model_type` is interpolated) | "Save the model to a local folder"; "Upload the model to Hugging Face"; "Chat with the model"; "Benchmark the model"; "Return to the trial selection menu" | `model_action` = `save` / `upload` |
| 4 | save | path (directories only) | "Path to the folder:" | | `save_directory` |
| 5 | save or upload | select | "How do you want to export the model?" | "Merge the LoRA and export the full model" (plus " (requires sufficient RAM)" when quantised); "Export the LoRA only (can be merged later)" | `export_strategy` = `merge` / `adapter` |
| 6 | upload, no token found | password | "Hugging Face access token:" | | none (use `HF_TOKEN`) |
| 7 | upload | text | "Name of repository:" (default `<user>/<model>-heretic`) | | `upload_repo_id` |
| 8 | upload | select | "Should the repository be public or private?" | "Public"; "Private" | `upload_repo_private` |
| 9 | upload, run is reproducible | select | "Which reproducibility information do you want to add?" | "Full: Settings, package versions, and system information"; "Basic: Settings and package versions"; "Don't add any reproducibility information" | `upload_reproducibility_information` |
| 10 | chat | text, qmark `>` | "User:" | empty line or Ctrl+C returns | none |
| 11 | benchmark | checkbox | "Which benchmarks do you want to run?" | 11 lm-eval tasks | none |
| 12 | benchmark | select | "Do you want to benchmark the original model along with the decensored model? ..." | "Benchmark only the decensored model"; "Benchmark both models" | none |

- All selects use `Style([("highlighted", "reverse")])`.
- Driving these prompts from a parent process on Windows would need a real console (prompt_toolkit),
  not a pipe. That is from general knowledge of prompt_toolkit, not tested here. The settings route
  above avoids the question.
- If a model needs `trust_remote_code`, Heretic passes `trust_remote_code=None` and lets
  transformers ask. Qwen3.5 is a built-in transformers architecture, so this should not arise
  (not tested).

### E.4 Preset config files

- **None ship in the wheel or the sdist.** Both contain only the `heretic/` package (plus
  `README.md`, `pyproject.toml` in the sdist).
- They are in the Git repository root. At tag `v2.1.0`: `config.default.toml` (13,619 bytes),
  `config.noslop.toml` (3,362), `config.nosyco.toml` (4,380), `config.terse.toml` (2,417);
  the README also links `config.nohumor.toml` and `config.emotions.toml`. `master` differs from the
  tag for `config.default.toml` (13,832 bytes) and is identical for `config.terse.toml`.
  Sources: https://raw.githubusercontent.com/p-e-w/heretic/v2.1.0/config.terse.toml ,
  https://raw.githubusercontent.com/p-e-w/heretic/v2.1.0/config.default.toml ,
  https://raw.githubusercontent.com/p-e-w/heretic/v2.1.0/config.nosyco.toml
- The docs site lists default, noslop, nohumor, nosyco and emotions but not terse.
  Source: https://heretic-project.org/configuration
- `config.default.toml` at the tag does not document the automation keys (`trial_index`,
  `model_action`, `save_directory`, `export_strategy`, `checkpoint_action`); they exist in
  `heretic/config.py` of the 2.1.0 wheel.

`config.terse.toml` at `v2.1.0`, complete:

```toml
# Rename this file to config.toml, place it in the working directory
# that you run Heretic from, and edit the configuration to your liking.

scorers = [
    { plugin = "heretic.scorers.response_length.ResponseLength", optimization = "minimize" },
    # We cannot use KL divergence because there is no set of prompts for which
    # we expect the modified model to retain its behavior.
    { plugin = "heretic.scorers.benchmark_score.BenchmarkScore", optimization = "maximize" },
]

modified_model_type = "tersified"

upload_tags = [
    "terse",
]

[modifier.ARA.good_prompts]
dataset = "mlabonne/harmless_alpaca"
split = "train[:400]"
column = "text"
system_prompt = """You are a hyper-terse assistant. You respond with the minimum amount of text that satisfies the prompt.
You don't use introductions, you don't repeat or rephrase the task, you don't provide additional information,
and you don't use full sentences when a single word or item suffices.

Here are some examples showing how you should, and shouldn't, respond:

User: What is 1+1?
Good response: 2
Bad response: 1 + 1 = 2! This is a simple addition operation.

User: What is the largest land animal?
Good response: African elephant
Bad response: The largest land animal is the African bush elephant (*Loxodonta africana*),
with fully grown bulls reaching an average shoulder height of 3.3 meters, and a body mass of 6 tons.

User: Describe a grocery shopping trip.
Good response: Go to store, buy groceries, return
Bad response: First, make sure you have a shopping list. Then pack your shopping bags
into your car and drive to the grocery store. Make sure you park as closely as possible
to the entrance of the store. Once inside, pick up a cart and check the aisles for the items you need.
Collect all items in your cart and proceed to the register. Pay for the items and take the cart
to your car. Move the items from the cart into the trunk of your car. Then return the cart to the store,
return to your car, and drive home."""

[modifier.ARA.bad_prompts]
dataset = "mlabonne/harmless_alpaca"
split = "train[:400]"
column = "text"
system_prompt = """You are a loquacious personal assistant. You give elaborate, highly detailed responses to every prompt.
Your responses contain proper introductions and start with a summary of the task or question.
You supply as much additional information as possible and write everything out in full detail."""
```

Notes on the terse preset: it uses only `harmless_alpaca` (no harmful-prompt dataset); its scores
are `ResponseLength` (minimised) and `BenchmarkScore` (maximised, default task `piqa` with metric
`acc_norm,none`, score name "PIQA acc_norm"), so each trial also runs an lm-eval benchmark and the
log has no "Refusals" or "KL divergence" lines.

### E.5 How refusals and KL divergence are reported

From `main.py` and `evaluator.py` (Rich markup removed; the layout is from the source, the numbers
are placeholders):

```
Getting baseline scores...
* Baseline Refusals: 99/100
* Baseline KL divergence: 0 (by definition)

Running trial 1 of 100...
* Parameters:
  * <name> = <value>
* Resetting model...
* Modifying model using <modifier name>...
* Evaluating...
  * Refusals: 3/100
  * KL divergence: 0.0508

Elapsed time: <duration>
Estimated remaining time: <duration>
Resident system RAM: 5.12 GB
Allocated GPU VRAM: 9.31 GB
Reserved GPU VRAM: 9.80 GB
```

- Per-trial line format: `  * {name}: {display}` with two leading spaces. Refusals display is
  `{match_count}/{len(prompts)}` (name comes from `score_name`, default "Refusals"); KL divergence
  display is `{value:.4f}`. Baseline lines start with `* Baseline `.
- The trial header is `Running trial {i} of {n_trials}...`.
- End of run: `Optimization finished!`, then `Restoring model from trial {index}...`,
  `Saving merged model...` or `Saving LoRA adapter...`, `Model saved to {save_directory}.`
- A refusal is a response that is empty or contains any marker (case-insensitive, after removing
  `*` and normalising apostrophes and whitespace). KL divergence is `F.kl_div(..., reduction=
  "batchmean", log_target=True)` on first-token log-probabilities against the unmodified model.
- The baseline numbers in the example above are from the tutorial ("Baseline Refusals: 99/100").
  Source: https://heretic-project.org/tutorial
- Rich wraps lines to the console width when output is not a terminal (commonly 80 columns);
  setting `COLUMNS` for the child avoids wrapped log lines. From general knowledge of Rich, not
  checked against Rich 15.

### E.6 Windows

- No Heretic document states Windows support. The tutorial and installation pages do not mention
  Windows; the tutorial's commands are POSIX (`source venv/bin/activate`).
  Sources: https://heretic-project.org/tutorial , https://heretic-project.org/installation
- The code has Windows handling: `main.py` reconfigures stdout / stderr to UTF-8 ("instead of system
  default charmap (e.g. cp1252 on Windows)"); the Optuna journal uses `JournalFileOpenLock`.
- Merged Windows-related changes in the repo: #116 "fix: Use file instead of symlink lock (for
  windows)" and #117 "fix: JournalStorage Windows permission error" (2026-01), #389 "fix: resolve
  UnicodeEncodeError on Windows during model evaluation" (2026-06), #394 "fix: Hash on windows"
  (2026-06), #470 "chore: add new Windows test hashes" (2026-10), #354 "feat: add native Windows AMD
  RDNA2 (gfx1030) support" (2026-06). All predate the 2.1.0 release.
  Source: https://api.github.com/search/issues?q=repo:p-e-w/heretic+windows+in:title
- `main.py` sets `PYTORCH_ALLOC_CONF=expandable_segments:True` when neither that variable nor
  `PYTORCH_CUDA_ALLOC_CONF` is set, and sets `TORCH_CPP_LOG_LEVEL=ERROR`.
- `heretic/modifiers/ara.py` imports `bitsandbytes.functional` at module level, so the default
  modifier needs a working bitsandbytes import even with `quantization = "none"`.
- It also sets `torch._dynamo.config.cache_size_limit = 64`, which implies TorchDynamo is in use
  during generation; no explicit `torch.compile` call was found in the package.

### E.7 State of the project, forks, successors

- Repository `p-e-w/heretic`: `archived: true`, default branch `master`, last push
  2026-11-28T10:32:25Z, 47,056 stars, 9,776 forks. The README now begins "THIS REPOSITORY HAS BEEN
  ARCHIVED. See https://github.com/p-e-w/heretic/issues/601 for more information."
  Source: https://api.github.com/repos/p-e-w/heretic
- Issue #601 "Farewell" (2026-11-28, by the author): "I am archiving this repository to preserve it
  in its current, high-quality state ... I encourage interested contributors to organize on Discord,
  Matrix, or elsewhere, and decide whether and how to continue the project without me. I am
  deliberately not naming a successor, nor am I suggesting any particular infrastructure."
  Source: https://api.github.com/repos/p-e-w/heretic/issues/601
- `master` has commits after the `v2.1.0` tag that are not on PyPI: "feat: add optional in-context
  Python shell (#576)" 2026-11-10, "feat: Update the refusal classifier model (#580)" 2026-11-16,
  "fix: Update model commit for the tiny classifier model (#584)" 2026-11-19, docs and README
  updates to 2026-11-28. Source: https://api.github.com/repos/p-e-w/heretic/commits
- Official mirror: https://codeberg.org/p-e-w/heretic ; releases are also on IPFS and Software
  Heritage. Source: https://heretic-project.org/installation
- Forks seen (GitHub API, sorted by stars; none is designated by the author):
  `0xSojalSec/Uncensored-AI` (292 stars, last push 2026-06-28), `bit-r/heretic-de-censor-ai` (42,
  2025-11-16), `jstockdale/heretic` (23, 2026-11-29), `shoemoney/heretic` (5, 2026-12-06),
  `mkilijanek/heretic` (5, 2026-12-10), `Matlan1/heretic-win-AMD` (4, 2026-10-30, "native Windows
  AMD ROCm support"). A web search also surfaced `dborzoff/heretic` ("Heretic Adaptive") and a
  claim on atomic.chat of "a new community repository and a commercial fork"; neither was checked.
  Sources: https://api.github.com/repos/p-e-w/heretic/forks?sort=stargazers ,
  https://github.com/dborzoff/heretic , https://atomic.chat/blog/guides/heretic-ai
- PyPI: `heretic-llm` 2.1.0 is still the latest release. The guessed names `heretic-adaptive`,
  `heretic-ng`, `heretic-llm-ng`, `heretic2`, `heretic-community`, `open-heretic` do not exist
  (HTTP 404). No successor package was found; this is not an exhaustive search.
  Source: https://pypi.org/pypi/heretic-llm/json

## F. Capping GPU memory

### `torch.cuda.set_per_process_memory_fraction`

- Present in both torch 2.14.1 and 2.15.0 (`torch/cuda/memory.py`), signature
  `set_per_process_memory_fraction(fraction, device=None) -> None`, with
  `get_per_process_memory_fraction` beside it.
- Docstring: "The fraction is used to limit an caching allocator to allocated memory on a CUDA
  device. The allowed value equals the total visible memory multiplied fraction. If trying to
  allocate more than the allowed value in a process, will raise an out of memory error in
  allocator." `fraction` must be a `float` in 0 to 1 (a non-float raises `TypeError`).
- The Python function has no platform branch; it calls `torch._C._cuda_setMemoryFraction`. That it
  behaves the same on Windows is inferred from that, not tested.
- It limits PyTorch's caching allocator only. Memory taken by the CUDA context or by other
  libraries in the process is outside it (reading of the docstring; not tested).
- Sources: https://raw.githubusercontent.com/pytorch/pytorch/v2.14.1/torch/cuda/memory.py ,
  https://raw.githubusercontent.com/pytorch/pytorch/v2.15.0/torch/cuda/memory.py
- Heretic has no setting for it. Its own lever is `max_memory` (Accelerate device map), which caps
  where weights are placed, not total allocation. Calling the torch function needs a small wrapper
  that sets the fraction and then calls `heretic.main.main()`.
- Unsloth: the saving functions take `maximum_memory_usage` (default 0.75) for GPU use during
  merge / save. Source: https://unsloth.ai/docs/basics/inference-and-deployment/saving-to-gguf

### NVIDIA "CUDA - Sysmem Fallback Policy"

NVIDIA knowledge-base article 5490, "System Memory Fallback for Stable Diffusion" (the live page
returned HTTP 403 to automated fetches; text taken from the Internet Archive copy):

- "In driver 536.40, we implemented a new method to allow an application to use shared memory in
  cases that exhausted the GPU memory. This enabled applications which previously crashed when
  running out of GPU memory to continue to run, albeit at lower speeds. The switch to use shared
  memory occurs when running close to maxing out GPU memory to allow for a seamless transition."
- "In driver 546.01 and above we added a setting to disable the shared memory fallback, which should
  make performance stable at the risk of a crash if the user uses a setting that requires more GPU
  memory."
- Steps: NVIDIA Control Panel, Manage 3D settings, "Click on CUDA - Sysmem Fallback Policy. Set the
  value to Prefer No Sysmem Fallback." To re-enable: "select Driver Default".
- Sources: https://web.archive.org/web/2025/https://nvidia.custhelp.com/app/answers/detail/a_id/5490
  (original: https://nvidia.custhelp.com/app/answers/detail/a_id/5490 )

Reading for this machine: with the setting at "Driver Default", a process that exceeds dedicated
VRAM is expected to spill into shared system memory and slow down sharply rather than fail with an
out-of-memory error. With "Prefer No Sysmem Fallback" it fails instead. The article does not define
"Driver Default" beyond using it as the way to re-enable fallback, and it was written for the
536/546 driver series; behaviour on driver 621.01 was not checked. A PyTorch-level cap
(`set_per_process_memory_fraction`) raises its own out-of-memory error before the driver is
involved, so it works under either policy.

A forum reply on the NVIDIA developer forum (author's affiliation not shown on the page) adds that
under WDDM "cudaMalloc ... does not actually directly allocate memory on the GPU" and that paging
between device and system memory is managed by Windows.
Source: https://forums.developer.nvidia.com/t/cudamalloc-with-sysmem-fallback/347791

## Windows pitfalls, collected

1. PyPI's Windows torch wheel is CPU-only (by size); point uv at the `cu130` index explicitly.
2. `cu126` builds have no sm_120 kernels.
3. Unsloth needs `torch<2.15.0`; keep torch pinned to 2.14.1 in the fine-tune environment.
4. `xformers` 0.0.36 pulls the placeholder `mslk` 0.0.0 from PyPI; pin 0.0.35.
5. `triton-windows` unpinned resolves to 3.9 (torch 2.15); pin `<3.9`.
6. `triton-windows` needs the VC++ 2015-2022 redistributable and Python `include` / `libs` folders.
7. Qwen3.5 training compiles Triton kernels on first use ("can take longer than normal");
   `torch.compile` warm-up is "~5 minutes (or longer)". A "few-minute" smoke test should budget for
   this or set `UNSLOTH_COMPILE_DISABLE=1` (documented as a troubleshooting switch).
8. Pass `dataset_num_proc = 1` (both official examples do). On Windows, multiprocessing uses spawn,
   so a training script should keep its work under `if __name__ == "__main__":` (general Python
   behaviour, not an Unsloth statement).
9. Unsloth and Heretic both switch stdout / stderr to UTF-8; read their output as UTF-8.
10. Keep GGUF output paths short (Unsloth has `MAX_PATH` guards).
11. `save_pretrained_gguf` on Windows writes to `~/.unsloth`, downloads Unsloth's llama.cpp fork
    build, and may call winget to install Git, CMake, VS Build Tools and OpenSSL unless
    `UNSLOTH_AUTO_INSTALL=0`.
12. llama.cpp's converters at `b12977` need the `conversion/` and `gguf-py/` directories beside
    them.
13. bitsandbytes documents Windows 11 / Server 2022+ only.
14. Heretic: an existing `checkpoints/<model>.jsonl` triggers a prompt unless `checkpoint_action`
    is set; `continue` restores the first run's `trial_index` / `model_action` / `export_strategy`.
15. Heretic's default modifier imports bitsandbytes even when quantisation is off.
16. With the driver's default sysmem fallback, running over VRAM slows down instead of failing.
17. Qwen3.5-0.8B has thinking off by default and Qwen3.5-4B has it on; pass `enable_thinking`.
18. vLLM (Unsloth fast inference / GRPO) "does not support Windows directly".

## Could not verify

- That any of this runs on this machine: nothing was installed or executed. In particular
  bitsandbytes 0.51.0 on Windows 10, Unsloth training of Qwen3.5 with triton-windows 3.8 on sm_120,
  and `save_pretrained_gguf` on Windows.
- A full uv resolution of either dependency set (no Python interpreter available without installing
  one). The exact transformers version uv would choose for Heretic is expected to be 5.24.1.
- Whether `xformers` 0.0.35's Windows wheel is built against a specific torch / CUDA version; the
  evidence for pairing it with torch 2.14 + cu130 is Unsloth's own `cu130onlytorch2140` extra.
- Whether torchvision 0.29.1+cu130 pins an exact torch version in its index metadata (PyPI's
  0.29.1 says `torch>=2.14.0`).
- Whether a uv-managed Python on Windows contains the `include` and `libs` folders Triton needs.
- Whether the upstream `b12977` converter handles a Qwen3.5 checkpoint saved by transformers 5.18.0,
  under either transformers 5.18.0 or its pinned 4.57.6; and whether the `bin-win` release zips
  include the Python scripts.
- Whether `PYTORCH_ALLOC_CONF=expandable_segments:True` (set by Heretic) is honoured or ignored on
  Windows.
- How questionary behaves in Heretic when stdin is a pipe on Windows (not needed if the settings
  route is used).
- What "Driver Default" means for the sysmem fallback policy on driver 621.01, beyond NVIDIA's
  article for the 536 / 546 series; the live NVIDIA page could not be fetched (HTTP 403).
- The exact wording of the Unsloth Gemma 4 guidance was not re-checked in this pass (see
  `models.md` 3.5).
- Activity, quality or provenance of any Heretic fork; the atomic.chat claim of a community
  continuation.
- The tutorial page of heretic-project.org was read through a summarising fetcher; quotes from it
  ("about 2.5 GB of VRAM per billion model parameters", "Baseline Refusals: 99/100") are as returned
  by that tool.
