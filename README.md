# Hearth

Local language models on your own GPU: chat, model management, and tools that act on this
computer under rules you control. Nothing leaves the machine unless you say so.

Built for one specific PC (Windows 10, RTX 5060 Ti 16 GB). What it can run, measured, is in
`docs/HARDWARE_REPORT.md` and `docs/BENCHMARKS.md`. How it is put together is in
`docs/ARCHITECTURE.md`.

## Launch

| How | Do this |
|---|---|
| App | Double-click **Hearth** on the Desktop or in the Start menu. Closing the window keeps it in the tray; "Quit Hearth" in the tray menu exits and stops the model runtime. |
| Browser | `hearth serve` prints an address like `http://127.0.0.1:7777/#token=...`. Open it. The part after `#` is the access token; keep it private. |
| Terminal | `hearth chat "question"` for one answer, `hearth chat` for a session. `hearth --help` lists everything. |

The app and `hearth serve` are the same server; if one is already running, the other attaches
to it.

The `hearth` command is at `target\release\hearth.exe` in this folder and, after a release,
at `%LOCALAPPDATA%\Programs\Hearth\hearth.exe`. Check the setup any time with `hearth doctor`.

## Update (release to "prod")

```powershell
.\scripts\release.ps1          # build everything, install, refresh shortcuts, git push
.\scripts\release.ps1 -Launch  # ...and start the app
```

It builds the web UI, the Rust workspace and the desktop shell, copies the result to
`%LOCALAPPDATA%\Programs\Hearth`, refreshes the Desktop and Start-menu shortcuts, and runs
`git push` if the repo has a remote (it says so when there is none; it never commits for
you). Your conversations and models are not touched.

To update a runtime (Ollama, llama.cpp), unpack the new release over `tools\ollama` or
`tools\llama.cpp` after checking its checksum, then `hearth runtime restart`.

## Add a model

- **From the Ollama library:** Models screen, "Recommended for this machine", Pull. Or
  `hearth models pull <tag>`, then `hearth models set <tag> --ctx 32768`.
  `hearth models recommend` shows what fits right now.
- **A GGUF file you already have:** Models screen, Import GGUF. Or
  `hearth models import C:\path\model.gguf --name my-model` (copies it into Ollama's store;
  Ollama does not quantize on import, so quantize first with
  `tools\llama.cpp\llama-quantize.exe` if you need to).
- **A GGUF that needs llama.cpp's levers** (for example a mixture-of-experts model with part
  of its experts in system RAM):
  `hearth models import C:\path\model.gguf --name big --provider llamacpp --ctx 32768 --n-cpu-moe 20`.
  Hearth starts `llama-server` with those flags whenever the model is used.
- Measure it: `hearth bench <name>` (or "Benchmark now"). Make it the default:
  `hearth models default <name>`.

Always set a context length. Ollama's own default on this card is 4,096 tokens, which cuts
off long conversations and breaks tool use; Hearth sends the model's saved context on every
request.

## Add a tool or an MCP server

MCP servers are listed in `%USERPROFILE%\.hearth\mcp.json` in the usual shape:

```json
{ "mcpServers": { "files": { "command": "npx", "args": ["-y", "some-mcp-server"] },
                  "remote": { "url": "http://127.0.0.1:9000/mcp" } } }
```

Or: `hearth mcp add files --command npx --arg -y --arg some-mcp-server`, then
`hearth mcp list`. In the app: Tools screen, MCP servers, Reload. A server's tools are named
`<server>__<tool>`, belong to the set `mcp:<server>`, and need your approval on every call
until you mark a specific tool "always allow". Switch tool sets per conversation in the chat
screen, or with `hearth chat --tools files,mcp:files`.

Built-in tools live in `crates/hearth-core/src/tools.rs`. A new one implements the `Tool`
trait (schema, `classify` for its permission tier, `run`) and is added in
`ToolRegistry::builtin`.

The Sauron launcher is wired in as the built-in MCP server `sauron` (see `docs/SAURON.md`).

## What tools may do

| Tier | Examples |
|---|---|
| Runs by itself | Reading, listing and searching inside the allowed folders; system status |
| Asks first | Writing in the workspace, running a command, opening an app or URL, fetching a web page, every MCP and Sauron tool |
| Never | Anything outside the allowed folders; `.ssh`, `.env`, browser profiles and other secrets; `sudo`/`runas`; package and service managers; disk, boot and power commands; network listeners; Hearth's own data |

Defaults: read `Documents`, `Downloads` and this project folder; write `hearth-workspace` in
your home folder. Change them on the Tools screen or with
`hearth config folders --read <dir> --write <dir>`. Every call is in the audit log
(`hearth audit`, or the Tools screen).

## Run a fine-tune

The Lab (fine-tuning with QLoRA, and Heretic) is version 2. See `docs/FINAL_REPORT.md` for
its current state and `lab/` for the pipelines.

## Where data lives

| What | Where |
|---|---|
| Conversations, settings, audit log, benchmarks | `%USERPROFILE%\.hearth\hearth.db` |
| MCP servers | `%USERPROFILE%\.hearth\mcp.json` |
| GGUF files run by llama-server | `%USERPROFILE%\.hearth\models\gguf` |
| Runtime logs and PID files | `%USERPROFILE%\.hearth\logs`, `...\run` |
| Models pulled through Ollama | `%USERPROFILE%\.ollama\models` |
| Files tools may write | `%USERPROFILE%\hearth-workspace` |
| Runtimes (Ollama, llama.cpp, Node, uv, llmfit) | `tools\` in this folder |
| The installed app | `%LOCALAPPDATA%\Programs\Hearth` |

## Uninstall cleanly

1. Quit Hearth from the tray, then `hearth runtime stop`.
2. Delete `%LOCALAPPDATA%\Programs\Hearth` and the two "Hearth" shortcuts (Desktop, Start menu).
3. Delete `%USERPROFILE%\.hearth` (Hearth's data) and, if you want the models gone too,
   `%USERPROFILE%\.ollama`.
4. Delete this project folder (it contains `tools\`) and `%USERPROFILE%\hearth-workspace`.

Nothing was installed system-wide, no service was registered, and no PATH or registry entry
was added, so that is everything.

## Develop

```powershell
$env:Path = "$HOME\.cargo\bin;$PWD\tools\node;$env:Path"
cargo build --release --workspace
cargo test --workspace
.\scripts\accept.ps1 v1        # the acceptance checks; `all` adds the Lab checks
```

State for whoever continues the work: `docs/PLAN.md`, `docs/PROGRESS.md`, `docs/DECISIONS.md`.
