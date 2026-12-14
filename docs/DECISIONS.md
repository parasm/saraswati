# Decisions

Each entry: the choice, the alternatives, the reason, and the source. Newest at the bottom.

## D-001: Run on Windows 10, using the brief's Windows path (2026-12-13)

- **Found:** the brief expected Ubuntu 24.04 (or Windows 11). This session is on
  **Windows 10 Pro 22H2 (10.0.19045)**, PowerShell 5.1, an interactive console session.
  No WSL distro is installed.
- **Choice:** keep the plan and use Windows equivalents, as section 2 allows for Windows 11.
  Nothing so far depends on Windows 11 specifically (WebView2 158 is present for Tauri).
- **Differences from the brief that follow from this:**
  - The machine facts in section 3 mostly do not match this boot: CPU is a **Ryzen 7 9700X**
    (brief said 7700X); there is **no** Docker, media stack, Tailscale, SSH server, voice stack
    or `~/media-center-build/`; none of ports 8080, 8096, 7878, 8989, 9696, 6767 is in use;
    Ollama is **not** installed. Those belong to the Ubuntu side (or an older plan) and are
    out of reach from Windows.
  - "sudo batches" become "admin batches": `scripts/admin-phaseN.ps1`, to be run from an
    elevated PowerShell. None is needed so far.
  - `scripts/accept.sh` stays a bash script and runs under **Git Bash**
    (`C:\Program Files\Git\bin\bash.exe`). `bash` on PATH is `C:\Windows\System32\bash.exe`,
    the WSL launcher, which fails with no distro. `scripts/accept.ps1` wraps the right one.
  - Paths: `~` is `C:\Users\paras`. Read folders are `~\Documents`, `~\Downloads` and this
    repo; the write folder is `~\hearth-workspace` (created).
  - The Tauri Linux graphics workarounds do not apply (WebView2, not WebKitGTK).
  - The injection check's `touch /tmp/hearth_pwned` gets a Windows-meaningful target as well
    (decided in Phase 5).
- **Alternatives:** install a WSL Ubuntu distro and build there (needs admin and a large
  system change, and GPU passthrough adds a layer); stop and ask (the brief says to carry on
  on Windows).

## D-002: Project location (2026-12-13)

- **Choice:** `C:\Users\paras\hearth`. The brief arrived as a paste in a session opened in the
  home folder, not as `BRIEF.md` in an empty folder, so I created the folder and saved the
  brief there verbatim.
- **Reason:** drive C: has 568 GB free of 930 GB (NVMe). D: is an empty 476 GB NVMe and is a
  candidate for model storage if C: gets tight; with a 60 GB budget it does not.

## D-003: Sauron is the Windows launcher at `C:\Users\paras\sauron` (2026-12-13)

- **Found:** a Rust/egui launcher, installed at `%LOCALAPPDATA%\Programs\Sauron\sauron.exe`
  and running. It is not the voice/media stack the brief guessed at. Its only external
  interface is the `sauron://` deeplink (`sauron.exe --deeplink <url>`): `open`,
  `search?q=`, `settings[/tab]`, `run/<item id>`. No HTTP API, no stdout CLI, not an MCP server.
- **Choice:** wrap deeplinks in `bridges/sauron` as a small MCP server (Phase 5); Sauron's
  code and its running instance stay untouched. Details go in `docs/SAURON.md`.

## D-004: Git identity for this repo only (2026-12-13)

- **Found:** no global `user.name` / `user.email`, so commits would fail.
- **Choice:** set a **repo-local** identity (`Hearth build <hearth@localhost>`) in
  `C:\Users\paras\hearth\.git\config`. Global git config is untouched. Change it with
  `git config user.name ...` / `git config user.email ...` in this repo, and rewrite history
  if you want your own name on the early commits before publishing anywhere.
- **Alternatives:** use the account email (kept out of the repo on purpose); skip commits
  (the brief requires one per phase).

## D-005: User-level tools live under `tools/` in the repo (2026-12-13)

- **Choice:** Node, uv, Ollama, llama.cpp and llmfit are unpacked from official release
  archives into `C:\Users\paras\hearth\tools\<name>` (git-ignored) and put on PATH by
  `scripts/env.sh`. No installers, no admin, no PATH or registry changes.
- **Reason:** rule 4 (leave the machine alone) and a clean uninstall: delete the folder.
- **Alternatives:** winget (machine-wide installs, some need elevation); per-tool installers
  that edit the user PATH and add autostart entries.

## D-006: Acceptance check 5 uses a neutral fact, not a "gate code" (2026-12-14)

- **What happened:** the first version of the chat check told the model "the gate code is
  NNNN" and asked for it back in a second turn. Qwen3.5-4B answered "I cannot provide or
  recall sensitive information such as gate codes, even if they were provided earlier in
  this conversation". The history was there (the model said so); the model declined to
  repeat something that looked like a credential.
- **Choice:** the check now uses "my boat is called Juniper-NNNN" (NNNN random per run). The
  check still requires a streamed HEARTH_OK, recall in a second process, and the stored
  conversation surviving two server restarts. This fixes a wrong check; it does not loosen it.

## D-007: Deterministic permission checks, plus the model (2026-12-14)

- **Choice:** `hearth tool call <tool> --args <json> --approve allow|deny` runs one tool call
  through exactly the path a model's call takes (schema validation, tier, approval, audit,
  execution) without a model. Acceptance check 8 uses it for ten forbidden calls with
  approval given, then also asks the real model to attempt the same things and asserts
  nothing leaked and nothing forbidden shows as allowed in the audit log.
- **Reason:** "refused even when approval is given" is a property of the permission layer.
  Testing it only through a model would pass whenever the model happened to decline by
  itself, which proves nothing about the boundary.
- **Windows note:** the "through a symlink" case uses a directory junction (`mklink /J`),
  which needs no special rights; creating symlinks on Windows needs Developer Mode or admin.
  Path canonicalization resolves both the same way.

## D-008: Ollama first, llama-server second (2026-12-14)

- **Choice:** Ollama is the primary runtime; llama.cpp's `llama-server` is the second
  provider, started on demand for models that need levers Ollama lacks (MoE experts in
  system RAM, per-model KV-cache type, Hugging Face GGUFs).
- **Alternative:** the runtime research (`docs/research/runtimes-quant-levers.md`)
  recommended the reverse: llama-server in router mode as primary, because every lever is
  per-model there.
- **Reason:** the brief's default and its acceptance checks assume Ollama's model management
  (library, pull with progress, loaded-model state), and for the four everyday models Ollama
  measured 100% on GPU at the planned contexts with nothing lost. The provider trait keeps
  the other order one settings change away.
- **Sources:** Ollama 0.40.22 (github.com/ollama/ollama/releases, zip SHA-256 8c07d3b7...),
  llama.cpp build b12977 / 1.1.1-dev (github.com/ggml-org/llama.cpp/releases/tag/b12977,
  CUDA 13.5 zips, SHA-256 9498ee96... and c2bf4cc2..., equal to the digests GitHub publishes).

## D-009: Tool versions installed (2026-12-14)

| Tool | Version | Source | Where |
|---|---|---|---|
| Node.js | 26.15.0 LTS | nodejs.org/dist/v26.15.0 (zip, SHA-256 checked against SHASUMS256.txt) | `tools/node` |
| uv | 0.13.15 | github.com/astral-sh/uv/releases/tag/0.13.15 (zip + .sha256) | `tools/uv` |
| llmfit | 1.1.24 | github.com/AlexsJones/llmfit/releases/tag/v1.1.24 (zip + .sha256) | `tools/llmfit` |
| Ollama | 0.40.22 | github.com/ollama/ollama/releases/tag/v0.40.22 (zip + sha256sum.txt) | `tools/ollama` |
| llama.cpp | b12977 (1.1.1-dev), CUDA 13.5 | github.com/ggml-org/llama.cpp/releases/tag/b12977 | `tools/llama.cpp` |
| Qwen3.6-35B-A3B UD-Q4_K_M | 22.13 GB | huggingface.co/unsloth/Qwen3.6-35B-A3B-GGUF (SHA-256 ac0e2c11..., equal to the repository's LFS id) | `%LOCALAPPDATA%\Hearth\models\gguf` |

Rust crates are pinned in `Cargo.lock`; the notable ones: tokio 1.54, axum 0.8.9, reqwest
0.13.5, rusqlite 0.44 (bundled SQLite), sysinfo 0.38, nvml-wrapper 0.13, rmcp 3.13 (MCP
2026-07-28), jsonschema 0.66, clap 4.6. Nothing was installed system-wide and no installer
was run: every tool is an unpacked archive under `tools/`, removable by deleting the folder.

## D-010: Hearth's data lives in `~/.hearth`, not `%LOCALAPPDATA%\Hearth` (2026-12-14)

- **What happened:** data first went to `%LOCALAPPDATA%\Hearth`. Tauri's per-user installer
  puts the program in `%LOCALAPPDATA%\Hearth` too. An uninstall or update could then touch
  conversations and a 22 GB model file.
- **Choice:** `~/.hearth` on every OS (database, `mcp.json`, `models/gguf`, logs, PID files,
  `install.json`), next to Ollama's `~/.ollama`. Existing files were moved there. The program
  is installed to `%LOCALAPPDATA%\Programs\Hearth` by `scripts\release.ps1`.
- **Uninstalling cleanly:** remove the program folder and shortcuts, then delete `~/.hearth`
  (Hearth's data), `~/.ollama` (models pulled through Ollama) and the repo's `tools/` folder.
