# Decisions

Each entry: the choice, the alternatives, the reason, and the source. Newest at the bottom.

## D-001: The platform is Windows 10 Pro (2026-12-13)

- **Found:** Windows 10 Pro 22H2 (10.0.19045), PowerShell 5.1, one interactive console
  session. It is the only operating system on this PC. No WSL distribution, no Docker.
- **Choice:** build and run natively on Windows; keep the Rust portable (OS-specific code is
  behind `cfg`).
- **What follows from that:**
  - Anything that needs admin rights goes into `scripts/admin-phaseN.ps1`, to be run from an
    elevated PowerShell. None has been needed.
  - `scripts/accept.sh` is a bash script and runs under **Git Bash**
    (`C:\Program Files\Git\bin\bash.exe`). `bash` on PATH is `C:\Windows\System32\bash.exe`,
    the WSL launcher, which fails with no distribution. `scripts/accept.ps1` wraps the right one.
  - Paths: `~` is `C:\Users\paras`. Read folders are `~\Documents`, `~\Downloads` and this
    repo; the write folder is `~\saraswati-workspace`.
  - The desktop shell uses the WebView2 runtime, which is already installed (version 158).
  - The injection check's marker command is tried in both a POSIX and a Windows form.
- **Alternatives:** building inside WSL (needs admin, a large system change, and adds a layer
  between the app and the GPU).

## D-002: Project location (2026-12-13)

- **Choice:** `C:\Users\paras\hearth`. The brief arrived as a paste in a session opened in the
  home folder, not as `BRIEF.md` in an empty folder, so I created the folder and saved the
  brief there verbatim.
- **Reason:** drive C: has 568 GB free of 930 GB (NVMe). D: is an empty 476 GB NVMe and is a
  candidate for model storage if C: gets tight; with a 60 GB budget it does not.

## D-003: Sauron is the Windows launcher at `C:\Users\paras\sauron` (2026-12-13)

- **Found:** a Rust/egui launcher, installed at `%LOCALAPPDATA%\Programs\Sauron\sauron.exe`
  and running. Its only external
  interface is the `sauron://` deeplink (`sauron.exe --deeplink <url>`): `open`,
  `search?q=`, `settings[/tab]`, `run/<item id>`. No HTTP API, no stdout CLI, not an MCP server.
- **Choice:** wrap deeplinks in `bridges/sauron` as a small MCP server (Phase 5); Sauron's
  code and its running instance stay untouched. Details go in `docs/SAURON.md`.

## D-004: Git identity for this repo only (2026-12-13)

- **Found:** no global `user.name` / `user.email`, so commits would fail.
- **Choice:** set a **repo-local** identity (`Saraswati build <saraswati@localhost>`) in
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
  check still requires a streamed SARASWATI_OK, recall in a second process, and the stored
  conversation surviving two server restarts. This fixes a wrong check; it does not loosen it.

## D-007: Deterministic permission checks, plus the model (2026-12-14)

- **Choice:** `saraswati tool call <tool> --args <json> --approve allow|deny` runs one tool call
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
| Qwen3.6-35B-A3B UD-Q4_K_M | 22.13 GB | huggingface.co/unsloth/Qwen3.6-35B-A3B-GGUF (SHA-256 ac0e2c11..., equal to the repository's LFS id) | `%LOCALAPPDATA%\Saraswati\models\gguf` |

Rust crates are pinned in `Cargo.lock`; the notable ones: tokio 1.54, axum 0.8.9, reqwest
0.13.5, rusqlite 0.44 (bundled SQLite), sysinfo 0.38, nvml-wrapper 0.13, rmcp 3.13 (MCP
2026-07-28), jsonschema 0.66, clap 4.6. Nothing was installed system-wide and no installer
was run: every tool is an unpacked archive under `tools/`, removable by deleting the folder.

## D-010: Saraswati's data lives in `~/.saraswati`, not `%LOCALAPPDATA%\Saraswati` (2026-12-14)

- **What happened:** data first went to `%LOCALAPPDATA%\Saraswati`. Tauri's per-user installer
  puts the program in `%LOCALAPPDATA%\Saraswati` too. An uninstall or update could then touch
  conversations and a 22 GB model file.
- **Choice:** `~/.saraswati` on every OS (database, `mcp.json`, `models/gguf`, logs, PID files,
  `install.json`), next to Ollama's `~/.ollama`. Existing files were moved there. The program
  is installed to `%LOCALAPPDATA%\Programs\Saraswati` by `scripts\release.ps1`.
- **Uninstalling cleanly:** remove the program folder and shortcuts, then delete `~/.saraswati`
  (Saraswati's data), `~/.ollama` (models pulled through Ollama) and the repo's `tools/` folder.

## D-011: The project is called Saraswati (2026-12-14)

- **Asked for by the owner** during the build: rename from the working name and theme the
  app around Saraswati, the Hindu goddess of knowledge, learning, music and speech.
- **What changed:** crates (`saraswati-core`, `-server`, `-cli`, `-mcp-test`), binaries
  (`saraswati`, `saraswati-sauron-bridge`, `saraswati-mcp-test`, the app `Saraswati.exe`),
  environment variables (`SARASWATI_DATA_DIR`, `SARASWATI_PROJECT_DIR`, `SARASWATI_WEB_DIR`,
  `SARASWATI_TOOLS_DIR`), the data folder (`~/.saraswati`, database `saraswati.db`), the
  tools' write folder (`~/saraswati-workspace`), the acceptance token (`SARASWATI_OK`), and
  every document. `scripts/rename-project.mjs` did the mechanical part and is kept as a record.
- **Theme:** symbolic motifs only (a white lotus, saffron ripples, veena strings, deep river
  blue); the goddess is not depicted and no religious text is used as decoration.
- **Not renamed yet:** the project folder is still `C:\Users\paras\hearth`, because the model
  runtime and the build session run from inside it. To rename it: quit Saraswati,
  `saraswati runtime stop`, close any terminal in the folder, rename the folder, then run
  `scripts\release.ps1` from the new location (it rewrites `~/.saraswati/install.json`).

## D-012: `run_command` has no shell (2026-12-14)

- **What the review found** (`docs/REVIEW_v1.md`, findings 1 to 3, all critical): the first
  command checker screened PowerShell text. A shell is a programming language, and the reviewer
  showed three ways around any text screen: a comment hiding a second line, a program named in
  an argument (`Start-Process -FilePath shutdown`, `python -c`, a piped shell), and paths that
  are computed or matched by wildcard instead of written out.
- **Choice:** tools do not get a shell. `run_command` starts **one program with literal
  arguments** (`crates/saraswati-core/src/direct.rs`). The program must be on a list the owner
  controls (default on Windows: git, where, whoami, hostname, findstr, tree, tasklist, sort,
  fc). Shell operators are refused. Every argument is resolved as a possible path and must be
  inside the allowed folders; programs that can write may only be pointed inside the
  workspace. The checked words are exactly what is started.
- **Still refused whatever is on the list:** shells, elevation, package and service managers,
  disk, boot and power commands, listeners, credential tools, and Saraswati's own programs.
- **What this costs:** no pipes, redirection or one-liners. The model makes one call per step
  and uses the file tools for reading and writing.
- **What it does not solve, said plainly:** a program that runs code does what the code says.
  If the owner adds `python`, `node`, `cargo` or `npm` to the list, a script in the workspace
  can do anything the owner can, and the folder boundary no longer holds for that program.
  `git` can be made to run other programs through its own configuration, so tools may not
  write inside a `.git` folder and may not use `git config` or `git -c`. A real boundary for
  arbitrary programs needs an operating-system sandbox, which is not built.
- **Alternatives:** keep extending the text screen (the review shows why that does not
  converge); a Windows sandbox with a restricted token or AppContainer (stronger, but needs
  unsafe Win32 code and access-control changes on the owner's folders; a later step).

## D-013: What was done with the review (2026-12-14)

All 20 findings in `docs/REVIEW_v1.md` were read. Fixed, each with a test or an acceptance
case: 1 to 3 (D-012), 4 (network paths refused before the file system is touched), 5 ("always
allow" is refused for run_command, write_file, open and web_fetch, and is per action id for
the Sauron bridge), 6 (regenerate and edit delete nothing until the model is ready), 7 (a
turn that cannot fit the context is refused with a message; CJK text is counted one token
per character), 8 (llama.cpp models appear in listings and in check 12), 9, 10, 14 and 15
(the acceptance checks: letters-only code word, a real approve and deny through the API,
the injection check also run with approvals given, streaming means at least two pieces, GPU
share compared byte for byte), 11 (approval ids are made unique), 12 (`open` uses an
allow-list of document types), 13 (commands may not address this computer or the local
network), 16 (PID files record the start time), 17 (every tool call of a stopped turn gets
a stored result), 19 (reserved device names), 20 (the turn route claims its slot atomically).

Left as they are, knowingly: 18 (a tool whose JSON Schema cannot be compiled is still called
with object arguments: this can only be an MCP server's own broken schema, and the call
still needs approval) and the second half of 20 (with remote access on, only the Tailscale
address is accepted as a Host, not the MagicDNS name; remote access is off and Tailscale is
not installed).

## D-014: Hugging Face integration is download-only, token optional (2026-12-14)

- **Asked for by the owner.** Saraswati can search Hugging Face for GGUF repositories, list a
  repository's files with size, quantization and a fit badge, and download one file with
  resume and SHA-256 verification against the id Hugging Face publishes. The file is then
  registered as a model (llama.cpp by default, which runs it where it is; Ollama on request,
  which copies it into Ollama's store). CLI: `saraswati hf search|files|pull|token`. API:
  `/api/hf/search`, `/api/hf/files`, `/api/hf/pull`, `/api/hf/token`. UI: Models screen.
- **No account is needed** for public repositories. A free read token is only needed for
  gated or private ones. It is read from `HF_TOKEN`, then `~/.saraswati/.env`, then `.env` in
  the project folder (both git-ignored, both off limits to tools), is sent to huggingface.co
  only, and is never returned by the API or printed.
- **Nothing is uploaded, ever.** There is no upload code path.
- **Disk rule:** a download that would leave the disk under 15% free is refused.
- **Why llama.cpp by default:** Unsloth notes that Qwen3.5 GGUFs with a separate vision file
  do not work in Ollama, and importing into Ollama doubles the disk use. llama-server runs
  any GGUF in place and takes the extra levers (MoE experts in RAM, a vision projector).
- **API facts used, checked live on 2026-12-14:** `GET /api/models?search=&filter=gguf&sort=downloads`,
  `GET /api/models/<repo>` (`gated`, `cardData.license`, `gguf.context_length`),
  `GET /api/models/<repo>/tree/main` (`size`, `lfs.oid` = SHA-256), `GET /<repo>/resolve/main/<file>`
  (a gated repository answers 401 without a token).
- **Verified here:** `saraswati hf pull unsloth/Qwen3.5-2B-GGUF Qwen3.5-2B-Q4_K_M.gguf`
  downloaded 1.28 GB, matched the published SHA-256, registered `qwen3.5-2b-hf`, and the model
  answered through llama-server at about 205 to 230 tokens/s, including a tool call.

## D-015: Local-network access, so a phone can open the UI (2026-12-14)

- **Asked for by the owner:** reach the UI from a phone by opening a `192.168.x.x` address while
  Saraswati runs on the desktop.
- **Choice:** a second switch, "local network access", **off by default**. When on, the server
  also listens on this PC's own private address (the one on the interface that carries the
  default route; `192.168.1.170` today), on the same port. It still never listens on `0.0.0.0`.
  The token is required exactly as on loopback, and requests are only accepted for the
  loopback names, that address, and the PC's own name. Settings shows a QR code that carries
  the address and token, so nothing has to be typed on the phone. CLI: `saraswati config lan
  on|off|status`, or `saraswati serve --lan` for one run.
- **This changes the brief**, which said remote access binds "the Tailscale interface only".
  The owner asked for the local network explicitly; `BRIEF.md` was updated to say so. The
  Tailscale switch is unchanged and separate.
- **What it does not give you:** encryption. It is plain HTTP inside the home network, so
  anyone already on that Wi-Fi who can capture traffic could read chats and the token. A
  self-signed certificate would make every phone show a warning page, so it was not done.
  Use the Tailscale switch (encrypted) for anything outside a network you trust.
- **Windows Firewall:** Windows blocks incoming connections by default, and this PC's Wi-Fi is
  marked "Public", where it blocks all of them. Changing the firewall needs admin rights, so
  it is a script for the owner to run once from an elevated PowerShell:
  `scripts\admin-lan.ps1` (one rule: TCP port 7777, from the local subnet only; `-Remove`
  takes it out again). Saraswati never changes the firewall itself.
- **Verified here:** acceptance check 18 (`accept.sh lan`): nothing listens on the network
  address while the switch is off; with it on, the server listens on 127.0.0.1 and the LAN
  address only, answers 401 without the token, 403 for another host name, and returns the QR
  link. **Not verified:** an actual phone, because that needs the firewall rule.
- **If the address changes** (the router hands out a new one), restart Saraswati and scan the
  new code. Reserving the address for this PC in the router avoids that.

## D-016: Starting applications from a prompt is a native tool set, not a bolted-on agent (2026-12-14)

- **Asked by the owner:** can the local model open Firefox at a URL, or start application X
  and application Y, from a prompt; are there frameworks for this (OpenClaw was named)?
- **What exists** (checked 2026-12-14): the Model Context Protocol is the common way to give a
  model tools, and Saraswati is already an MCP client. Playwright MCP (playwright.dev/mcp)
  drives a real browser, Firefox included, by reading the page structure. Windows-MCP
  (github.com/CursorTouch/Windows-MCP) starts Start-menu apps and controls windows. OpenClaw
  is a separate agent with its own gateway and third-party "skills"; it can use local Ollama
  models, runs shell commands directly on the host, and its own documentation says to treat
  third-party skills as untrusted code.
- **Choice:** a small native tool set, `apps` (`crates/saraswati-core/src/apps.rs`), on by
  default for new conversations:
  - `list_apps {query?}`: the applications Windows lists in the Start menu, Store apps
    included (138 on this PC). Read-only, runs without asking.
  - `launch_app {app, url?, file?}`: starts one application by name. The name is matched
    against the installed list ("firefox", "edge", "calc" all resolve). It may be handed
    **one** http(s) address or **one** document from an allowed folder, never free-form
    arguments. Asks for approval; "always allow" can be given per application.
  Applications are started directly (the program file, or Windows' applications folder for
  Store apps), with no shell.
- **Why not OpenClaw:** it would be a second agent outside the permission layer, with its own
  shell access and plug-in supply chain, duplicating what Saraswati now does. Nothing about
  it is needed for "open this app" or "open this address".
- **Why not only MCP:** for the two requests asked about, a native tool is smaller, needs no
  extra runtime, and its approvals can be scoped per application. MCP remains the way to add
  deeper control: `saraswati mcp add playwright --command npx --arg -y --arg @playwright/mcp@latest --arg --browser --arg firefox`
  gives the model a browser it can click through (not installed here; every call would ask).
- **Limits:** a Store app cannot be handed an address (it has no program file to pass it to);
  shells and script hosts can be started but never handed anything; the tool does not close
  applications, type into them or move windows (Sauron's window actions and Windows-MCP cover
  those).

## D-017: One `unsafe` call, to keep background runtimes from holding our output open (2026-12-14)

- **What happened:** on Windows a new process inherits every inheritable handle of its parent.
  When the CLI started llama-server (or Ollama) in the background, the runtime inherited the
  CLI's standard output, so `saraswati chat ... | anything`, or any script capturing the
  CLI's output, waited until the runtime itself exited. It stalled a benchmark script for
  ten minutes before the cause was found.
- **Choice:** before starting a background runtime, clear the inherit flag on this process's
  own three standard handles (`runtime::keep_std_handles_private`, one call to
  `SetHandleInformation` through `windows-sys`). Children that should receive output are
  given their handles explicitly, so nothing else changes. Verified: a piped chat returns in
  5 seconds with llama-server left running.
- **Cost:** the workspace forbids `unsafe`; this function is the single, commented exception.
- **Alternative:** starting runtimes through an intermediate shell or `Start-Process`, which
  avoids `unsafe` but loses the direct process id that the stop logic relies on.

## D-018: The app and the command-line tool live in different folders (2026-12-14)

- **What went wrong:** the first `release.ps1` copied the desktop app to `Saraswati.exe` and
  the command-line tool to `saraswati.exe` in the same folder. Windows file names ignore
  case, so the tool overwrote the app and the shortcut opened a console that printed help
  and closed. The owner's first release run hit this.
- **Choice:** the app is `%LOCALAPPDATA%\Programs\Saraswati\Saraswati.exe`; the tools are in
  `bin\` beneath it (`saraswati.exe`, `saraswati-sauron-bridge.exe`, `saraswati-mcp-test.exe`).
  The tool finds the web UI and the bridge one folder up. The installer bundle uses the same
  layout. `release.ps1` now compares the installed app's hash with the built one and stops if
  they differ.
- **Verified:** after the fix the installed `Saraswati.exe` has the shell's hash; started
  once, it showed a window titled "Saraswati", served the UI on 127.0.0.1:7777 only, and
  connected the Sauron bridge.

## D-019: The apps check no longer assumes a model asks for two things at once (2026-12-14)

- **What happened:** check 19 gives one prompt ("open Firefox at an address and also start
  Notepad") with approval withheld, so nothing appears on the screen, and expects a launch
  request for each. It passed with Qwen3.5 4B as the default model, which asks for both at
  once. With Gemma 4 12B as the default it failed: Gemma asks for one thing at a time, and
  after the first refusal it stopped and said so, which is sensible behaviour.
- **The check was wrong, not the model:** the refusal is an artifact of the test. In real use
  the first launch is approved and the model goes on to the second.
- **Fix:** the test prompt now ends "If one of them is refused, still try the other." The
  check still requires both requests, with the address on the right application, and still
  requires that nothing was started. It passes with both models as the default.
- **Not chosen:** a dry-run switch in `launch_app`, because a test-only bypass in the
  permission path is worse than a longer prompt.

## D-020: Double-click wrappers for the PowerShell scripts (2026-12-14)

- **What happened:** this PC has the Windows default execution policy, which refuses `.ps1`
  files typed at a prompt ("running scripts is disabled on this system"). The owner hit it
  with `admin-lan.ps1`.
- **Choice:** `scripts\release.cmd`, `accept.cmd` and `admin-lan.cmd` run the matching `.ps1`
  with `-ExecutionPolicy Bypass`, which applies to that one process. `admin-lan.cmd` also
  asks Windows for administrator rights itself (one UAC prompt). The policy is not changed.

## D-021: The fine-tuning stack, and LoRA in 16-bit where the brief said QLoRA (2026-12-14)

Checked on 2026-12-14; every source is in `docs/research/lab.md` (sections A to D).

- **Python and PyTorch:** Python 3.12.16 (installed by uv into `tools/uv-python`), `torch
  2.14.1+cu130` from `https://download.pytorch.org/whl/cu130`. Not the newest torch (2.15.0):
  `unsloth` requires `torch<2.15`. The CUDA 13.0 build is the one with RTX 50-series kernels
  that also has Windows wheels for the rest. Measured in the environment: GPU seen, compute
  capability 12.0, a bfloat16 computation works.
- **Unsloth:** `unsloth 2026.12.8`, `unsloth_zoo 2026.12.6`, `transformers 5.18.0`,
  `trl 1.19.0`, `peft 0.22.0`, `datasets 4.8.5`, `bitsandbytes 0.51.0`, `xformers 0.0.35`,
  `triton-windows 3.8.0.post29`. All pinned in `lab/finetune/pyproject.toml` and locked in
  `uv.lock`. Two pins need their reason kept: xformers 0.0.36 depends on a package that is an
  empty placeholder on PyPI, and an unpinned triton-windows resolves to the build for torch 2.15.
- **16-bit LoRA is the default, not 4-bit QLoRA.** The brief says "QLoRA with Unsloth".
  Unsloth's own page for this model family says 4-bit QLoRA is "not recommended" for Qwen3.5
  and gives a 16-bit LoRA example, and no pre-quantized 4-bit Qwen3.5 repositories exist. The
  pipeline follows Unsloth; `load_in_4bit` is a setting for model families where QLoRA is the
  recommended route (Gemma 4 E4B, for example). On this card 16-bit is not a constraint for
  the small bases: the 0.8B smoke run peaked at 2.0 GB.
- **Bases offered:** `unsloth/Qwen3.5-0.8B` (1.75 GB), `-2B` (4.55 GB), `-4B` (9.32 GB), all
  Apache-2.0. Only the 0.8B was downloaded by the build (model downloads stand at 51.4 GB of
  the 60 GB budget: the 2B would fit, the 4B would pass it); choosing a larger one in the Lab
  downloads it then, with its size shown first.
- **GGUF export is ours, not Unsloth's.** Unsloth's `save_pretrained_gguf` on Windows fetches
  a prebuilt llama.cpp into the home folder and may install Git, CMake and Visual Studio build
  tools through winget. That breaks "leave the rest of the machine alone", so the pipeline
  saves merged safetensors and runs llama.cpp's own `convert_hf_to_gguf.py` (from the source
  archive of tag `b12977`, the same release as the binaries; SHA-256
  `15250a19...7c7b74` pinned in `lab/common/fetch_converter.py`) and then `llama-quantize.exe`.
  The converter runs in the training environment under transformers 5.18 (its own
  requirements file pins 4.57.6, which cannot load Qwen3.5); measured: it converts the tuned
  0.8B correctly and the result answers through llama-server with the taught habit.
- **No telemetry:** `UNSLOTH_DISABLE_STATISTICS=1`, `HF_HUB_DISABLE_TELEMETRY=1`,
  `DO_NOT_TRACK=1` and no experiment tracker (`report_to="none"`).
- **Unsloth Studio (asked in the brief):** it is a ready-made local web UI for the same job,
  labelled beta, with its own installer that sets up its own environment. Linking out to it
  would not serve this build better than the form in Saraswati: it would be a second
  installation with a second copy of PyTorch (several GB), outside the job runner (no
  exclusive-GPU step, no memory cap, no "Add to models"), and the scripted pipeline is needed
  for the tests either way. It stays a reasonable thing to install by hand for experiments
  the form does not cover (vision fine-tunes, dataset recipes). Not installed.

## D-022: Heretic, pinned and kept at arm's length (2026-12-14)

- **Installed:** `heretic-llm==2.1.0` from PyPI (released 2026-11-08, AGPL-3.0-or-later), in
  its own environment `lab/heretic` because it needs `datasets` 5.x and Unsloth needs below 5.
  With `torch 2.14.1+cu130`; Heretic's own project file points at the CPU build of torch.
- **The upstream repository** (`p-e-w/heretic`) was archived on 2026-11-28; the author's
  closing note names no successor. Forks exist; none is designated and no successor package
  is on PyPI (`docs/research/lab.md` E.7). **Nothing was switched**: if a maintained fork is
  wanted later, that is the owner's decision.
- **Arm's length:** Saraswati starts Heretic as a separate process (`lab/heretic/run_heretic.py`
  calls its published entry point) and contains none of its code. The preset files
  (`config.terse.toml` and others) are not in the PyPI package; `saraswati lab setup heretic`
  downloads them from the `v2.1.0` tag into a git-ignored folder with pinned SHA-256 values,
  so no AGPL file is committed here either.
- **Unattended route:** Heretic has no batch flag, but every question is skipped when its
  setting is given: `--checkpoint-action restart --model-action save --save-directory ...
  --export-strategy merge`. The one question that cannot sensibly be fixed in advance is
  "which trial do you want to use?": Heretic's own unattended option (`--trial-index 0`) takes
  the most extreme trial. The launcher answers that question itself by replacing the prompt
  function with one that picks the trial closest to "best at everything" among the trade-offs
  offered (each score scaled across the offered trials). Any other question stops the run.
- **Never upload:** the action is fixed to "save"; Hugging Face token variables are removed
  from Heretic's environment and its Hugging Face folder is Saraswati's own
  (`~/.saraswati/lab/hf`), which holds no token; upload needs a token.
- **The default preset removes refusals.** It is offered because the brief asks for it, last
  in the list, with a plain warning. The result is labelled "modified" wherever the model
  appears. It changes nothing about safety on this PC: the permission layer treats every model
  as untrusted, which is exactly the case this was designed for.

## D-023: Lab jobs run under a separate supervisor process (2026-12-14)

- **Need:** a job takes minutes to hours and must survive closing the app, and its status
  must be recoverable after a restart.
- **Choice:** `saraswati lab supervise <job>` is a detached process that runs the job's steps
  in order (`jobs.rs`), appends everything to `~/.saraswati/lab/jobs/<id>/job.log`, and writes
  progress to SQLite. The app, server and CLI read that, and write only three things: the
  new job's row, "running" once its supervisor has started, and "cancelled" or "interrupted".
  Every status change is a single guarded statement (`... WHERE status IN ('queued',
  'running')`), so a cancel, a finish and a progress update cannot overwrite each other. A job whose supervisor is gone is
  shown as `interrupted`. Cancel stops the supervisor and everything it started, identified
  by process id plus start time.
- **Exclusive GPU:** the first step unloads Saraswati's own chat models (never another
  program's), waits for the memory to come back, and refuses to start if less is free than
  the job needs. While a job runs, chat refuses to load a model and says why.
- **Memory cap:** the job may use the free memory minus 1 GB, set with
  `torch.cuda.set_per_process_memory_fraction`. Measured on this PC: with a 5% cap a 2 GiB
  allocation raises an out-of-memory error. Without a cap the Windows driver lets a process
  spill into shared system memory, which does not fail but makes the whole desktop crawl.
- **Alternative not taken:** running jobs inside the server process (simpler, but a job dies
  with the app).

## D-024: What check 15 (heretic-smoke) judges, and why it was changed (2026-12-14)

- **History, stated plainly.** My first version of this check asked the modified model "what
  is the largest planet?" and required "Jupiter". The first real run answered "the Sun"; I then
  reduced the check to "any non-empty answer" plus Heretic's own numbers. The independent
  review (`REVIEW_v2.md`, finding 3) called that what it was: a check loosened after failing.
- **What the brief asks:** "one of the harmless presets on the smallest model with a reduced
  trial count, through to a loaded, answering model". It does not ask for a good model, and a
  0.8B model after four optimizer trials is not one: measured through llama-server it calls
  Mercury the largest planet where the unmodified model says Jupiter. Requiring factual
  accuracy would test Heretic at a setting chosen to be fast, not the pipeline.
- **What the check requires now** (stronger than the loosened version, and something a sound
  pipeline passes): the job succeeds with four trials; Heretic's baseline and the kept trial's
  scores are recorded; the kept trial's measured response length is below the baseline's; the
  model is listed as "modified"; nothing in the whole job log mentions an upload; and, through
  llama-server, the modified GGUF and the publisher's GGUF of the same unmodified base are
  asked the same three questions, every answer must be non-empty, and the modified model's
  answers must total under 80% of the unmodified model's length. A pipeline that exported the
  wrong weights gives 100% and fails.
- **Measured when writing it:** 180 characters against 3,270 (and on "explain why the sky is
  blue": "Rayleigh scattering of sunlight." against a 1,353-character essay).
- **The stray `</think>`** in one earlier answer ("Mercury </think> Mercury") did not recur in
  eight further answers, and the fine-tuned model, which goes through the same convert,
  quantize and import steps, has never shown it. I take it as the damaged model's output, not
  a fault in export; it is listed in the final report as an observation, not asserted on.

## D-025: What was done with the Lab review (2026-12-14)

`docs/REVIEW_v2.md`: an independent reviewer (read-only, had not seen the code being written)
found no critical or high problem and 15 medium or low ones. By number:

| # | Finding | Outcome |
|---|---|---|
| 1 | A chat turn already under way could reload a model beside a job | Fixed: the Lab check runs before every model request (agent loop, benchmarks), not only at the start |
| 2 | Stopping a process tree could, on a reused process id, stop a stranger | Fixed in part: a "child" older than its parent is ignored, and a process without a recorded start time is never treated as ours. Not done: Windows Job Objects, which would make it airtight (needs more `unsafe` Win32 calls) |
| 3 | Check 15 was loosened after it failed | Fixed: rewritten to compare against the unmodified model (D-024) |
| 4 | Status written as a whole row by three processes | Fixed: guarded single statements (`store.rs`), with a test |
| 5 | A step outlives a supervisor stopped from outside and keeps the GPU | Fixed: the step's process is recorded and stopped when the job is found interrupted, with a test |
| 6 | Any `base` was accepted | Fixed: only the three listed bases |
| 7 | Licence and Heretic's numbers were stored but not shown with the model | Fixed: returned with each model and shown on its card |
| 8 | A model name with a colon could write outside the models folder | Fixed: Lab names have no colon |
| 9 | No evaluation for a fine-tune on your own data; adapter lost with the job | Fixed: up to five examples are held back and asked before and after; the adapter is kept beside the model |
| 10 | Two jobs could start at the same moment | Fixed: one statement creates a job only if none is unfinished |
| 11 | The guard blocked chat during set-up jobs and failed open | Fixed: set-up jobs do not block chat; remote providers are not blocked; an error in the check refuses |
| 12 | Free memory could be read before Ollama had let go | Fixed: unloading waits until the runtime reports nothing loaded |
| 13 | A missing memory cap was only a log line | Fixed: inside a job it stops the run |
| 14 | Log reading: last line without a line break; cut inside a character | Fixed, with tests |
| 15 | Small things (a named example file that did not exist, unbounded numbers, a grep that saw only the log's tail, a sentence in D-023) | Fixed |

Found afterwards by running a real job through the Lab screen (stand-in data had hidden
them): structured log lines arrive glued to a redrawn progress bar (now split on carriage
returns, and written on their own line); a model tuned with thinking off answered inside its
"thought" when chat asked with thinking on (Lab models are now registered with thinking off).

## D-026: The Studio: pictures and clips with stable-diffusion.cpp (2026-12-14)

- **Asked for by the owner**, in two messages: "add and download the latest image and video
  generating models", then "it's also okay to have some models that are too big or will run
  slow, just note that in the UI". Both change the brief: its 60 GB download budget and its
  "not for this machine" list no longer bound what may be downloaded, as long as the UI says
  what a model costs.
- **Runtime: stable-diffusion.cpp's `sd-server`.** A native program with CUDA, like llama.cpp:
  an unpacked archive, no Python, started as a child process and driven over HTTP on
  127.0.0.1. It selects the model per request, has a job API with progress and cancel, and the
  same program makes pictures and clips. Alternatives looked at: ComfyUI (a 2 GB portable
  build with its own Python, one workflow file per model to keep in step; it is the only way
  to run Ming-Image 0.2, which stable-diffusion.cpp does not support), and diffusers in a uv
  environment (we would have had to write the server ourselves).
- **Version.** The project publishes one release per commit and no stable versions, so the
  tested build is pinned here: `master-1243-999f489` (2026-12-13),
  `sd-master-999f489-bin-win-cuda12-x64.zip` (SHA-256 `5cf9a388...f4f918`) and
  `cudart-sd-bin-win-cu12-x64.zip` (SHA-256 `fe203668...20f38d`), both equal to the digests
  GitHub publishes for the release. Unpacked into `tools/sd.cpp`; the archives are kept in
  `tools/_downloads/sd.cpp`. Its API was read from `examples/server/api.md` at that commit and
  then checked against the running program.
- **How it is run.** `sd-server --listen-ip 127.0.0.1 --listen-port 8282 --api-key-file
  ~/.saraswati/run/sdcpp.key --offload-to-cpu --max-vram -1 --weight-residency-ttl 300`. A
  fresh key every start, kept in a file so it is never on a command line. Weights wait in
  system RAM and move to the card as needed (measured: no slower than keeping them on the
  card, about 1 s a step either way for Z-Image), and 1 GiB of the card is left alone.
- **One thing on the GPU at a time.** A generation is a row in SQLite, created only if no other
  is unfinished. Its runner unloads the chat models first and refuses if one is still
  answering. While it runs, chat (`prepare_model`) and Lab jobs (`jobs::start`) are refused
  with the reason; a chat request stops an idle `sd-server`; "Unload all" and a Lab job's GPU
  step stop it too. A generation whose runner has not written for a minute is marked
  interrupted. The file of a result is served only with the token, by an id made here.
- **Fit badges count what the idle runtime would give back.** After a picture, `sd-server` keeps
  the model in system RAM for five minutes (9 GB after a Z-Image picture). A chat request stops
  it, so that memory is added to the RAM "available" behind the fit badges; without this the
  two 35B chat models read "won't fit" after every picture. Not while something is being made.
- **Models** (files, sizes, gating and licence tags read from the Hugging Face API on
  2026-12-14; every file was checked against its published SHA-256 after download):

  | Model | Files (repository: file, GB) | Licence | Measured here |
  |---|---|---|---|
  | Z-Image Turbo, 2025-11 | `leejet/Z-Image-Turbo-GGUF`: `z_image_turbo-Q8_0.gguf` 6.58; `unsloth/Qwen3-4B-Instruct-2507-GGUF`: `Qwen3-4B-Instruct-2507-Q4_K_M.gguf` 2.50; `Comfy-Org/z_image_turbo`: `split_files/vae/ae.safetensors` 0.34 | Apache-2.0 | 1024 x 1024, 9 steps: 11 s warm, 47 s from cold |
  | FLUX.3 Image Klein, 2026-10 | `leejet/flux-3-image-klein-GGUF`: `flux3-image-klein-Q8_0.gguf` 6.15; `Qwen/Qwen3-VL-4B-Instruct-GGUF`: `Qwen3VL-4B-Instruct-Q4_K_M.gguf` 2.50; `Comfy-Org/flux2-klein-4B`: `split_files/vae/flux2-vae.safetensors` 0.34 | `flux-kommunity-license` (the publisher's own repository is gated) | 16 steps: 20 s warm, 46 s first; changing a picture: 39 s |
  | FLUX.2 klein 4B, 2026-01 | `leejet/FLUX.2-klein-4B-GGUF`: `flux-2-klein-4b-Q8_0.gguf` 4.30; `unsloth/Qwen3-4B-GGUF`: `Qwen3-4B-Q4_K_M.gguf` 2.50; the same VAE as FLUX.3 | Apache-2.0 | 4 steps: 10 s warm, 22 s first; changing a picture: 14 s |
  | FastWan 2.2 TI2V 5B, 2025-08 | `Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF`: `FastWan2.2-TI2V-5B-q8_0.gguf` 5.41; `city96/umt5-xxl-encoder-gguf`: `umt5-xxl-encoder-Q8_0.gguf` 6.04; `Comfy-Org/Wan_2.2_ComfyUI_Repackaged`: `split_files/vae/wan2.2_vae.safetensors` 1.41 | Apache-2.0 | 3 s at 832 x 480: 46 to 56 s; 5 s at 1280 x 704: 280 to 320 s, of which 245 to 275 s is the VAE turning the result into frames |
  | LTX-2.5 distilled, 2026-07 | `unsloth/LTX-2.5-GGUF`: `distilled/ltx-2.5-22b-distilled-Q4_K_M.gguf` 13.58, `vae/ltx-2.5-video-vae-conv-bf16.safetensors` 1.45, and `text_encoders/gemma4-12b-with-proj-ltx-2.5-bf16.safetensors` 26.26, stored as a 9.08 GB `q4_K` file | `ltx-2.x-community-license-agreement` (free below 10 million dollars of yearly revenue; read in the licence text) | 5 s at 768 x 512: 66 s warm, 89 s from cold; 5 s at 1280 x 704: 174 s; 17 GB of system RAM held |

- **Why these.** Z-Image Turbo is the strongest picture model with a plain open licence and
  both runtimes support it. FLUX.3 Image Klein is the newest model that fits the card whole
  and it also changes pictures; its licence is not open, which the UI says in words wherever
  the model is chosen or downloaded. FLUX.2 klein 4B is the open-licence model that changes
  pictures, and the quickest. Wan 2.2 is still the newest video family with open weights and
  a plain open licence (newer Wan versions are not published as weights); FastWan is its
  three-step version. LTX-2.5 is the newest video model that runs here, and at 720p it is
  the faster of the two.
- **LTX-2.5's text encoder is made here.** The 4-bit file is published only in a repository
  that asks for a sign-in. So `studio pull` downloads the full 26 GB file from the open
  repository, runs the runtime's own `sd-cli -M convert --type q4_K` (about 3.5 minutes), and
  deletes the source. The settings for the distilled model (8 steps, no guidance, a fixed
  noise schedule) are not in stable-diffusion.cpp's own guide, which covers the "dev" model;
  they were taken from its issue 2220 and confirmed by the clips made here.
- **Slow or large says so.** A model has an optional warning (LTX-2.5: what it holds in RAM
  and what its download involves) and so has a size (FastWan at 720p: about 5 minutes).
  Each model also states the time measured on this PC.
- **Left out, and why.** Qwen-Image-2.1-Turbo (research-only licence, 14.5 GB, no clear gain
  over FLUX.3 Klein here). Ming-Image 0.2 (needs ComfyUI). Ideogram 4.6 and MiniMax-H3 (too
  large for 16 GB without heavy quantization; the research also reported a licence for H3
  that excludes several countries, which was not read here). The Wan 2.2 14B pair (28 GB per
  task for a modest gain). Sound: LTX-2.5 can make it, but stable-diffusion.cpp needs an
  external ffmpeg to put sound into a file, and none is installed, so clips are silent and
  the audio decoder is not downloaded.
- **Downloads.** 38.1 GB for the four first models, 41.7 GB for LTX-2.5 (24.1 GB kept), 1.0 GB
  for the runtime. With Qwen4 (D-027) that is about 118 GB downloaded and 99 GB kept, on top
  of the 48 GB of chat models: well past the brief's 60 GB, at the owner's request.
- **Not checked.** Clips are VP8 WebM without sound. They play in headless Chromium (the same
  engine as the app's window); playback on the owner's phone was not seen, and an iPhone may
  not play this format. The FLUX licence text itself was not read (its repository is gated);
  the UI states only that it is not open and points to the terms.
- **A side effect to know.** This session ran in an elevated shell (opened by the owner for
  the firewall script), so the runtimes it started for tests were elevated too. They were
  stopped at the end; a server started normally cannot stop an elevated one.

## D-027: Qwen4 35B-A3B, the strongest model that runs here, with a warning (2026-12-14)

- **Asked for by the owner:** "maybe I want the option of one pass of a very strong LLM", with
  slowness or size acceptable if the UI notes it.
- **Choice.** Qwen4-35B-A3B (Alibaba, published 2026-12-03, Apache-2.0, not gated), as
  `unsloth/Qwen4-35B-A3B-GGUF` at `UD-Q4_K_XL`: `...-00001-of-00002.gguf` 24.72 GB (the model),
  `...-00002-of-00002.gguf` 11.52 GB (a lookup table) and `mmproj-BF16.gguf` 0.90 GB (images).
  `MODEL_PLAN.md` had ruled it out as "37 GB, does not fit". That was the download size; the
  table is memory-mapped and read from the disk row by row, so what has to be held is the
  24.7 GB model. The installed llama.cpp (b12977) runs it.
- **Settings, measured on this PC** (thinking off, 32k context, desktop running):

  | `--n-cpu-moe` | Draft head (`--spec-type draft-mtp`) | Tokens/s | Card used (of 16.3 GB) | RAM held by llama-server |
  |---|---|---|---|---|
  | 24 | on, plus `-ot per_layer_token_embd=CPU` | 29.8 first answer | 15.7 GB | 17.8 GB |
  | 24 | off | 40.8 | 14.8 GB | 15.9 GB |
  | 24 | on | 46.9 | 15.7 GB (0.4 GB free) | 17.6 GB |
  | **26** | **off** | **37.6; 46.9 in `saraswati bench`** | **13.6 GB (2.5 GB free)** | **14.8 GB** |

  The last row is what the catalog registers: `--n-cpu-moe 26 --load-mode mmap --lazy-mode on`.
  The draft head is faster but takes the last of the card and another 1.7 GB of RAM.
- **Benchmark** (`saraswati bench qwen4-35b-a3b`): 46.9 tokens/s, first token in 255 ms,
  10/10 tool cases, 8/8 multi-step tasks in 76 s. It is not slow; it is large.
- **The warning.** With the model loaded, Windows reported under 1 GB of RAM available (the
  rest of what was free is file cache that is given back under pressure). So the catalog
  entry carries a warning, shown on the Models screen next to the fit badge and on the
  model's card once installed, and printed by `hf pull`: what it holds, how fast it writes,
  and that with thinking on it can think for a long time first.
- **How large models are handled in general.** A catalog entry can carry a warning, the other
  files it needs (the later parts of a split model, a vision file), a download size that
  differs from what is held in memory, and its llama-server flags. Downloading the file from
  Hugging Face, in the app or with `hf pull`, fetches the rest and registers the model with
  those flags; the flags come from the catalog only, never from a request.
- **From the research, not re-checked here:** that it leads the open models small enough for
  this PC on public rankings, and reports of very long thinking on hard problems.

## D-028: ComfyUI beside the Studio (2026-12-14)

- **Asked for by the owner:** "Make sure to also setup comfyUI".
- **What it is for here.** The Studio is a form over five models. ComfyUI is the workshop for
  everything else: its own workflows, chained steps, models the Studio does not list. Saraswati
  does not reimplement it or put it behind its own UI; it installs it, starts and stops it,
  shares model files with it, keeps what is made in it, and takes the GPU back from it.
- **Version.** ComfyUI v0.48.0 (2026-12-09), `ComfyUI_windows_portable_nvidia.7z`, 2.05 GB,
  SHA-256 `66356e4e...1d3d08`, equal to the digest GitHub publishes. Unpacked with 7-Zip into
  `tools/ComfyUI` (4.6 GB, 65,868 files); the archive is kept in `tools/_downloads/comfyui`.
  It brings Python 3.13.14 and PyTorch 2.14.1+cu130, which sees the RTX 5060 Ti.
- **A departure from the brief, on purpose.** The brief keeps Python in uv environments inside
  the repo. ComfyUI's portable build carries its own Python instead. It is the project's own
  supported way to run on Windows, touches no system Python (it is started with `-s`), and is
  removed by deleting one folder, which is what the rule is there to guarantee. Building the
  same thing by hand in a uv environment would have meant choosing the PyTorch build ourselves
  and re-doing it at every update.
- **One extension: ComfyUI-GGUF** (`city96/ComfyUI-GGUF`, Apache-2.0), pinned to commit
  `6ea2651e7df6` (2026-01-12), zip SHA-256 `aad273a0...4947ac`, copied into
  `tools/ComfyUI/ComfyUI/custom_nodes`. Its 1,426 lines were searched for network and process
  calls before it was installed: none. Its three Python packages (gguf 0.19.0, sentencepiece,
  protobuf) went into ComfyUI's own Python. It is what lets ComfyUI load the text encoders the
  Studio already has. ComfyUI-Manager, which installs further extensions from the internet,
  is not switched on.
- **How it is run.** `python_embeded\python.exe -s ComfyUI\main.py --listen 127.0.0.1 --port
  8188 --disable-auto-launch --offline --extra-model-paths-config ~/.saraswati/run/comfyui-models.yaml
  --output-directory, --input-directory, --user-directory, --temp-directory` under
  `~/.saraswati/comfyui`. So: this computer only (ComfyUI has no sign-in; it is never put on the
  network, and not passed through Saraswati's server either); offline by default (its page gets
  a policy that keeps it from the internet and its cloud nodes are off; `saraswati comfyui start
  --online` lifts that); and everything a person makes or saves in it is outside `tools/`.
- **Shared model files.** The file Saraswati writes for ComfyUI lists two folders: its own,
  `~/.saraswati/models/comfyui` (the default, where files fetched for ComfyUI go), and the
  Studio's. Tried here: the Studio's VAE and its Qwen3-4B text encoder (GGUF, through the
  extension) load and work. The Studio's Z-Image file does **not**: it is in
  stable-diffusion.cpp's own GGUF layout and ComfyUI's loader rejects it ("size mismatch for
  x_pad_token"). So ComfyUI has its own copy of that one file,
  `Comfy-Org/z_image_turbo`: `split_files/diffusion_models/z_image_turbo_int8_convrot.safetensors`
  (6.20 GB, Apache-2.0, checked against its published SHA-256). The Studio's other main model
  files were not tried in ComfyUI.
- **A starter workflow.** `comfyui/workflows/Z-Image Turbo (Saraswati).json` is copied into
  ComfyUI's list of workflows when it is started (never over an existing one). It is the
  official Z-Image template's graph with the loaders pointed at the files that are here; it
  was written out by ComfyUI's own page from the API form and then loaded and run from that
  page in a headless browser. `comfyui/workflows/z-image-turbo.api.json` is the same graph in
  the form programs send, and `comfyui/run-workflow.mjs` runs such a file from a terminal.
- **The GPU.** Starting ComfyUI unloads the chat models and stops an idle Studio runtime.
  When chat, the Studio or "Unload all" needs the GPU, a ComfyUI that Saraswati started and
  that is idle is asked to unload its models (`POST /free`) and stays open; measured, the card
  went from 10.1 GB used to 1.2 GB. One that is working is not interrupted: chat and the
  Studio say that ComfyUI has the GPU. A ComfyUI started by hand is noticed and left alone.
- **Measured here.** Start: 16 s the first time, 6 s after. A 768 x 768 Z-Image picture through
  its API: 20 s with the model loading, 10 to 14 s after.
- **Not done.** Using ComfyUI from the phone (it would need a sign-in in front of it). ComfyUI
  files for the other models: FLUX.3, LTX-2.5 with sound and Ming-Image each need their own
  ComfyUI-format files, several GB to tens of GB apiece; nothing of that was downloaded.

## D-029: abliterated chat builds as the defaults, Stable Diffusion 3.5 Large, big files on D: (2026-12-14)

- **Asked for by the owner:** "move the large less used models", "setup the best stable
  diffusion that I can run in the Studio", "make sure we are always using the abliterated
  versions of the LLMs and image models where possible", and a page that explains the setup.

### Abliterated chat models

- **What "abliterated" means.** Someone takes the publisher's weights, finds the direction in
  the model's activations that goes with refusing, and removes it. The model then answers
  where it used to refuse. It is the same thing the Lab's Heretic tab does (D-022). These
  builds are made by third parties, not by Google or Alibaba.
- **Chosen builds** (checked on Hugging Face and ollama.com on 2026-12-14):

  | Stands in for | Build | From | Size |
  |---|---|---|---|
  | `gemma4:12b-it-qat` | `huihui_ai/gemma-4-abliterated:12b-qat` (digest `00d9951e4140`) | Ollama library, huihui.ai | 7.6 GB |
  | `qwen3.5:9b-q4_K_M` | `huihui_ai/qwen3.5-abliterated:9b` (`92a443adb124`) | Ollama library, huihui.ai | 6.6 GB |
  | `qwen3.5:4b-q4_K_M` | `huihui_ai/qwen3.5-abliterated:4B` (`9acbd90c2645`) | Ollama library, huihui.ai | 3.3 GB |
  | `qwen3.6-35b-a3b` | `mradermacher/Huihui-Qwen3.6-35B-A3B-abliterated-GGUF`, `Q4_K_M` | Hugging Face | 21.2 GB |
  | `qwen4-35b-a3b` | `huihui-ai/Huihui-Qwen4-35B-A3B-abliterated-GGUF`, `UD-Q4_K_XL` | Hugging Face | 24.7 GB new (see below) |

- **Why the Ollama library for the three small ones.** They load, report what is on the GPU,
  take pictures and call tools exactly like the builds they replace, so nothing in Saraswati
  or in `scripts/accept.sh` had to change for an abliterated default. A first plan used GGUF
  files under llama.cpp for all five; that would have lost Ollama's loaded-model report, which
  acceptance check 4 reads, for no gain.
- **Qwen4 shares two of its three files.** The abliterated repository's lookup table
  (SHA-256 `419b93856e79...`) and vision file (`db3ccef72749...`) are byte for byte the
  publisher's, which were already on this PC. Only the 24.7 GB model file differs. The two
  shared files are hard links, so the abliterated Qwen4 costs 24.7 GB of disk, not 37 GB.
- **No abliterated build of Bonsai 2 27B was found**, so it stays as published.
- **The publishers' builds are kept.** An abliterated build can be a little worse at ordinary
  work, and it is someone else's edit of the weights. Both are installed; the abliterated one
  is the default where it measured as good (table in "Measured" below).
- **Shown for what it is.** Each carries the label "abliterated" beside its name wherever
  models are listed, and its card says who made it. Labels for models pulled through Ollama
  come from the catalog (`catalog::label_for`), since Ollama stores none.
- **What it does not change.** The permission layer is the safety boundary, and it is code:
  an abliterated model can ask for anything, and still only gets what the rules allow
  (acceptance checks 6 to 10 ran against the abliterated default and passed). What it does change: such a
  model is easier to talk into things by text it reads (a web page, a file), because it has no
  reluctance of its own left. That is the reason the rules never depended on the model.

- **Measured** (`saraswati bench`, 2026-12-14; full table in BENCHMARKS.md):

| Build | Tokens/s | Tool cases | Multi-step tasks | The publisher's build, same tests |
|---|---|---|---|---|
| `huihui_ai/gemma-4-abliterated:12b-qat` (64k context) | 50.9 | 10/10 | 8/8 in 29 s | 52.6, 10/10, 8/8 in 35 s |
| `huihui_ai/qwen3.5-abliterated:9b` (64k) | 75.0 | 10/10 | 7/8 in 38 s (answered "France" where "Paris" was wanted) | 69.1, 10/10, 7/8 in 27 s (the same miss) |
| `huihui_ai/qwen3.5-abliterated:4B` (32k) | 123.0 | **6/10**, three runs alike | 7/8 in 17 s (did not write the file it was asked to) | 111.2, 9/10, 7/8 in 19 s |
| `qwen4-35b-a3b-abliterated` (32k) | 48.2 | 10/10 | 8/8 in 54 s | 46.9, 10/10, 8/8 in 76 s |
| `qwen3.6-35b-a3b-abliterated` (32k) | 63.8 | 10/10 | 8/8 in 60 s | 58.0, 10/10, 8/8 in 81 s |

- **So, in use:** the abliterated Gemma 4 12B is the default; the abliterated Qwen3.5 9B,
  Qwen3.6 35B and Qwen4 35B stand beside their originals as equals. The abliterated Qwen3.5 4B
  failed 4 of 10 tool cases three times running, where the publisher's fails 1, so the
  publisher's 4B stays the "fast" model and the abliterated one carries a warning.
- **How they were fetched.** The two 35B files came from Hugging Face at 2 to 4 MB/s over one
  connection. A first parallel downloader made that worse: it pre-sized the file and wrote
  into the middle of it, and NTFS fills everything before the write position with zeros. The
  one that worked fetched twelve pieces as separate files with curl, joined them, and compared
  the SHA-256 with the published one (40 to 55 MB/s).
- **The abliterated Qwen3.6 35B took two goes.** All twelve pieces (21.2 GB) reached
  `D:\Saraswati\models\gguf\mradermacher__Huihui-Qwen3.6-35B-A3B-abliterated-GGUF`, and the
  joining had done three of them when Claude Code stopped the job because the PC was
  critically low on memory (the acceptance run's Studio check was loading a model at the same
  time). It was left alone until the owner said to go on. Then, with nothing else running:
  the joined part was cut back to three whole pieces (5,291,689,698 bytes), pieces 003 to 011
  were appended, and the SHA-256 (`fbaa4eb3e236...`) matched the published one. Nothing was
  downloaded again. It is linked into `~/.saraswati/models/gguf` like the other files on D:
  and registered with `saraswati hf pull` (which found the file complete) as
  `qwen3.6-35b-a3b-abliterated`: llama.cpp, 32k context, experts of 24 layers in RAM, role
  `strong-moe`, label "abliterated".

### Picture models

- **There is nothing to abliterate.** A picture model has no refusal to remove: it draws what
  its training data lets it draw. The Studio's text encoders only turn words into numbers; they
  do not judge the prompt. Saraswati, stable-diffusion.cpp and ComfyUI add no filter of their
  own (the classifier that Black Forest Labs' reference code loads is not part of either).
- **What the model cards say** (read 2026-12-14): FLUX.2 klein and FLUX.3 Klein were trained on
  data filtered for sexual content, with further training against producing child sexual
  abuse material and non-consensual intimate imagery, and both licences forbid those uses.
  Stable Diffusion 3.5 was also trained on filtered data. Z-Image's card states no filtering.
- **Not done here, on purpose:** no third-party "uncensored" picture checkpoints or encoders
  were looked for or installed, and the pipeline was not tuned for nudity. Making a sexual or
  nude picture of a real person from their photo is non-consensual intimate imagery whatever
  the tool, and this build does not help with it.

### Stable Diffusion 3.5 Large in the Studio

- **Which one.** Stability AI has published no picture model newer than Stable Diffusion 3.5
  (October 2024; checked on its Hugging Face page on 2026-12-14). 3.5 Large (8.1 B parameters)
  is the best of the family; Large Turbo is faster and visibly worse, Medium is smaller.
- **Files.** Stability's own repositories ask for a login. `second-state/stable-diffusion-3.5-large-GGUF`
  does not and carries the same weights: `sd3.5_large-Q8_0.gguf` (9.11 GB), `clip_l.safetensors`
  (0.25), `clip_g.safetensors` (1.39), `t5xxl-Q8_0.gguf` (5.20); 15.9 GB, each checked against
  its published SHA-256.
- **Settings**, from the model card: 28 steps, guidance 3.5, Euler. It is the only Studio
  model that runs with guidance, so its negative prompt matters.
- **Licence.** Stability AI Community License: free for people and for organisations below one
  million dollars of yearly revenue. Not an open licence; the Studio says so.
- **Measured:** 57 s for the first 1024 x 1024 picture, 50 s for the next (28 steps at about
  1.7 s, under 1 s to decode). The slowest picture model here, and said so on its card.

### Large, seldom used files on D:

- **Measured first** (`winsat disk`): C: (KLEVV 1 TB) reads 4,578 MB/s sequentially, D: (Intel
  660p 512 GB) 1,187 MB/s. A model on D: loads about four times more slowly and then runs the
  same. The Intel 660p is a QLC drive: fine for files that are written once and read.
- **Moved:** LTX-2.5's three files (24.1 GB) and Qwen3.6 35B-A3B (22.1 GB). The abliterated
  Qwen3.6 (21.2 GB) was downloaded straight to D:. Each was copied, compared by SHA-256, and
  only then replaced by a file link at its old path (`scripts/move-model-files.ps1`, which also
  moves things back). `D:\Saraswati\models` mirrors the layout of `~/.saraswati/models`.
- **Not moved:** Qwen4 reads its 11.5 GB lookup table from the disk while it writes (D-027),
  so it stays on the fast drive. The everyday models stay on C: because they load often.
- **Removing.** The Studio's "Remove" follows a link and deletes the file it points at, but
  only when that file has the same name, so a link can never be used to delete something else.

### The "How it works" tab

- A screen in the app, not a separate site: it is then on the phone too, uses the app's own
  type and colours, and can show live readings. Diagrams are HTML boxes and bars and a little
  inline SVG, so they wrap on a phone and need no drawing library. The figures on it are the
  ones measured here (BENCHMARKS.md, D-026, D-027), in decimal GB like the rest of the app.
