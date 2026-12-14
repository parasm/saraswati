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
