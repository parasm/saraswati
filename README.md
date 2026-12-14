# Saraswati

Local language models on your own GPU: chat, model management, and tools that act on this
computer under rules you control. Nothing leaves the machine unless you say so.

Built for one specific PC (Windows 10, RTX 5060 Ti 16 GB). What it can run, measured, is in
`docs/HARDWARE_REPORT.md` and `docs/BENCHMARKS.md`. How it is put together is in
`docs/ARCHITECTURE.md`.

## Launch

| How | Do this |
|---|---|
| App | Double-click **Saraswati** on the Desktop or in the Start menu. Closing the window keeps it in the tray; "Quit Saraswati" in the tray menu exits and stops the model runtime. |
| Browser | `saraswati serve` prints an address like `http://127.0.0.1:7777/#token=...`. Open it. The part after `#` is the access token; keep it private. |
| Terminal | `saraswati chat "question"` for one answer, `saraswati chat` for a session. `saraswati --help` lists everything. |

The app and `saraswati serve` are the same server; if one is already running, the other attaches
to it.

### From your phone (same Wi-Fi)

1. Once, from an elevated PowerShell (right-click, "Run as administrator"):
   `scripts\admin-lan.cmd` (double-click it and accept the Windows prompt; or run `.\scripts\admin-lan.ps1` in an administrator PowerShell). It adds one Windows Firewall rule: port 7777, from your local
   network only. `-Remove` takes it out.
2. Switch on **Local network access** in Settings ("Use from your phone"), or run
   `saraswati config lan on`, then restart Saraswati.
3. Scan the QR code in Settings with the phone's camera. It opens
   `http://192.168.x.x:7777` with the access token included. On the phone, "Add to Home
   Screen" makes it a full-screen app.

It is off by default, still needs the token, and only listens on this PC's own network
address. It is plain HTTP inside your home network, so use it on a network you trust. If the
router gives this PC a new address, restart Saraswati and scan again.

The `saraswati` command is at `target\release\saraswati.exe` in this folder and, after a release,
at `%LOCALAPPDATA%\Programs\Saraswati\bin\saraswati.exe` (the app itself is `Saraswati.exe` one folder up; they cannot share a folder because Windows file names ignore case). Check the setup any time with `saraswati doctor`.

## Update (release to "prod")

```powershell
.\scripts\release.ps1          # build everything, install, refresh shortcuts, git push
                               # (or double-click scripts\release.cmd)
.\scripts\release.ps1 -Launch  # ...and start the app
```

It builds the web UI, the Rust workspace and the desktop shell, copies the result to
`%LOCALAPPDATA%\Programs\Saraswati`, refreshes the Desktop and Start-menu shortcuts, and runs
`git push` if the repo has a remote (it says so when there is none; it never commits for
you). Your conversations and models are not touched.

To update a runtime (Ollama, llama.cpp), unpack the new release over `tools\ollama` or
`tools\llama.cpp` after checking its checksum, then `saraswati runtime restart`.

## Add a model

- **From the Ollama library:** Models screen, "Recommended for this machine", Pull. Or
  `saraswati models pull <tag>`, then `saraswati models set <tag> --ctx 32768`.
  `saraswati models recommend` shows what fits right now.
- **From Hugging Face:** Models screen, "From Hugging Face": search, open a repository, pick a file
  (each shows its size and whether it fits), Download. Or `saraswati hf search <words>`,
  `saraswati hf files <owner/name>`, `saraswati hf pull <owner/name> <file>`. Downloads resume
  and are checked against the published SHA-256. No account is needed for public models; for a
  gated one, accept its terms on huggingface.co and save a read token in Settings (or
  `saraswati hf token set`). Nothing is ever uploaded.
- **A GGUF file you already have:** Models screen, Import GGUF. Or
  `saraswati models import C:\path\model.gguf --name my-model` (copies it into Ollama's store;
  Ollama does not quantize on import, so quantize first with
  `tools\llama.cpp\llama-quantize.exe` if you need to).
- **A GGUF that needs llama.cpp's levers** (for example a mixture-of-experts model with part
  of its experts in system RAM):
  `saraswati models import C:\path\model.gguf --name big --provider llamacpp --ctx 32768 --n-cpu-moe 20`.
  Saraswati starts `llama-server` with those flags whenever the model is used.
- **A model that is large or slow for this PC** is allowed, and says so: its card carries a
  warning with what to expect. The strongest one that runs here is Qwen4 35B-A3B
  (`qwen4-35b-a3b`, 37 GB on disk): Models screen, "Recommended for this machine", Download; or
  `saraswati hf pull unsloth/Qwen4-35B-A3B-GGUF UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf`,
  which also fetches the second part and the vision file and registers the model with the
  flags it needs. It is already downloaded on this PC.
- **Abliterated builds** (refusals removed by a third party, not by the publisher) are in the
  same list, labelled "abliterated". Installed: Gemma 4 12B (the default), Qwen3.5 9B, Qwen3.5 4B,
  Qwen3.6 35B-A3B and Qwen4 35B-A3B; the publishers' builds are kept beside them. Measured against the
  originals in `docs/BENCHMARKS.md`: four are as good, the 4B is worse at using tools and its
  card says so. To go back: `saraswati models default gemma4:12b-it-qat`. What a model may do
  on this PC is decided by the rules in "What tools may do", never by the model, and that is
  the same for these builds.
- Measure it: `saraswati bench <name>` (or "Benchmark now"). Make it the default:
  `saraswati models default <name>`.

Always set a context length. Ollama's own default on this card is 4,096 tokens, which cuts
off long conversations and breaks tool use; Saraswati sends the model's saved context on every
request.

## Add a tool or an MCP server

MCP servers are listed in `%USERPROFILE%\.saraswati\mcp.json` in the usual shape:

```json
{ "mcpServers": { "files": { "command": "npx", "args": ["-y", "some-mcp-server"] },
                  "remote": { "url": "http://127.0.0.1:9000/mcp" } } }
```

Or: `saraswati mcp add files --command npx --arg -y --arg some-mcp-server`, then
`saraswati mcp list`. In the app: Tools screen, MCP servers, Reload. A server's tools are named
`<server>__<tool>`, belong to the set `mcp:<server>`, and need your approval on every call
until you mark a specific tool "always allow". Switch tool sets per conversation in the chat
screen, or with `saraswati chat --tools files,mcp:files`.

Built-in tools live in `crates/saraswati-core/src/tools.rs`. A new one implements the `Tool`
trait (schema, `classify` for its permission tier, `run`) and is added in
`ToolRegistry::builtin`.

The Sauron launcher is wired in as the built-in MCP server `sauron` (see `docs/SAURON.md`).

## Open applications from a prompt

With the `apps` tool set on (it is by default), you can say "open Firefox at example.org" or
"start Spotify and Notepad". The model finds the application in the installed list and asks to
start it; you approve on the card. An application can be handed one web address or one
document from an allowed folder, nothing else. To stop being asked for one application, choose
"Always allow" on its card, or `saraswati config always-allow launch_app:spotify`.

For a browser the model can actually click through (forms, buttons), add the Playwright MCP
server: `saraswati mcp add playwright --command npx --arg -y --arg @playwright/mcp@latest --arg --browser --arg firefox`.

## What tools may do

| Tier | Examples |
|---|---|
| Runs by itself | Reading, listing and searching inside the allowed folders; system status; listing installed applications |
| Asks first | Writing in the workspace, starting a program from the allowed list, starting an application, opening a document or URL, fetching a web page, every MCP and Sauron tool |
| Never | Anything outside the allowed folders; `.ssh`, `.env`, browser profiles and other secrets; `sudo`/`runas`; package and service managers; disk, boot and power commands; network listeners; Saraswati's own data |

Defaults: read `Documents`, `Downloads` and this project folder; write `saraswati-workspace` in
your home folder. Change them on the Tools screen or with
`saraswati config folders --read <dir> --write <dir>`. `run_command` has no shell: it starts one program with plain arguments, and only programs on
your list (`saraswati config programs`, or the Tools screen). Adding an interpreter such as
`python` lets a script do anything you can do, so add those deliberately. Every call is in the audit log
(`saraswati audit`, or the Tools screen).

## Run a fine-tune

The Lab trains a small add-on (LoRA) for a small model on your own examples, converts the
result to GGUF and adds it to your models, labelled **fine-tuned**. In the app: the **Lab**
screen. From a terminal:

```
saraswati lab status                 # is everything ready?
saraswati lab setup finetune         # once: creates the Python environment in the repo (about 4 GB)
saraswati lab finetune --smoke       # a 3-minute end-to-end test on a built-in example set
saraswati lab dataset check my.jsonl # validate your own data first
saraswati lab finetune --dataset my.jsonl --base unsloth/Qwen3.5-2B --preset standard --name my-model
saraswati lab jobs                   # history; `lab logs <id> -f`, `lab cancel <id>`, `lab rm <id>`
```

- **Dataset:** a JSONL file, one conversation per line:
  `{"messages": [{"role": "user", "content": "..."}, {"role": "assistant", "content": "..."}]}`.
  A `system` message may come first. A few dozen examples is the minimum for a habit to stick;
  the built-in test uses 150.
- **Presets:** `quick` is 60 steps (minutes; shows that your data and the pipeline work);
  `standard` is three passes over the data.
- **Bases:** Qwen3.5 0.8B (1.75 GB download), 2B (4.55 GB), 4B (9.32 GB), all Apache-2.0. The
  base is downloaded the first time it is used.
- A job runs in the background and survives closing the app. Chat models are unloaded while
  it runs, and chat tells you so if you try. One job at a time.

### Modify a model with Heretic

Heretic is an optimizer that edits a model's weights to change one behaviour. It is not
fine-tuning and needs no data from you. The result is labelled **modified** everywhere and is
saved on this PC only; nothing is ever uploaded.

```
saraswati lab setup heretic          # once (about 4 GB, shares most files with the other environment)
saraswati lab heretic --smoke        # shorter answers, smallest model, 4 trials
saraswati lab heretic --base unsloth/Qwen3.5-2B --preset nosyco --trials 40
```

Presets: `terse` (shorter answers), `nosyco` (less flattery), `noslop` (fewer stock phrases),
and `default`, which is Heretic's own default and suppresses refusals. More trials give a
better result and take longer: Heretic's own default is 100, and its author quotes 30 to 40
minutes for a 4B model on a faster card than this one. Heretic is `heretic-llm` 2.1.0
(AGPL-3.0-or-later), run as a separate program; its repository was archived in November 2026
(`docs/DECISIONS.md` D-022).

## Make pictures and clips (the Studio)

The Studio screen makes a picture or a short silent clip from a description, on this PC. It
uses [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp), a native program
like llama.cpp (no Python), which Saraswati starts when it is first needed.

| Model | Makes | Licence | On disk | Measured on this PC |
|---|---|---|---|---|
| Z-Image Turbo (`z-image-turbo`) | pictures | Apache-2.0 | 9.4 GB | about 11 s a picture |
| FLUX.3 Image Klein (`flux3-klein`) | pictures, and changes a picture you give it | FLUX Kommunity License (not open: non-commercial) | 9.0 GB | about 20 s a picture |
| FLUX.2 klein 4B (`flux2-klein-4b`) | pictures, and changes a picture you give it | Apache-2.0 | 7.1 GB | about 10 s a picture |
| Stable Diffusion 3.5 Large (`sd35-large`) | pictures | Stability AI Community License (not open: free below 1 million dollars of yearly revenue) | 15.9 GB | about 50 s a picture (28 steps) |
| FastWan 2.2 5B (`fastwan22-5b`) | clips up to 5 s, from text or starting from a picture | Apache-2.0 | 12.9 GB | about 50 s for 3 s at 480p; about 5 min for 5 s at 720p |
| LTX-2.5 distilled (`ltx25-distilled`) | clips up to 5 s, from text or starting from a picture | LTX-2 Community License (not open: free below 10 million dollars of yearly revenue) | 24.1 GB | about 1 min for 5 s at 768 x 512; about 3 min at 720p. Large for this PC: holds about 17 GB of RAM while it works |

- **In the app:** Studio, choose Picture or Clip, a model, describe it, "Make the picture".
  The result appears beside the form and stays in the gallery ("Made here") until you delete
  it. "More settings" has steps, the seed (same seed and settings, same result) and what to
  leave out.
- **From a terminal:** `saraswati studio image "a lotus on a still pond at dawn" -o lotus.png`,
  `saraswati studio video "..." --seconds 3 -o clip.webm`,
  `saraswati studio image "make it night" -m flux2-klein-4b --image lotus.png` (changes a
  picture), `saraswati studio status | list | cancel`.
- **Models:** all six are downloaded. `saraswati studio rm-model <id>` (or Remove on the Studio
  screen) deletes one; `saraswati studio pull <id>` (or Download) fetches it again, resumable and
  checked against the published SHA-256. LTX-2.5 is the exception in size: fetching it again
  downloads 41 GB and then spends a few minutes making its text encoder smaller.
- **Which Stable Diffusion.** Stability AI has released no picture model newer than Stable
  Diffusion 3.5 (October 2024), and 3.5 Large is its best. It is slower than the others here
  (28 steps, where the distilled models need 4 to 16) and keeps guidance on, so "what to leave
  out" has a strong effect.
- **No content filter is added.** Saraswati, stable-diffusion.cpp and ComfyUI do not check
  prompts or results. What a model will draw is decided by what it was trained on. That is
  different from a chat model's refusals, so there is no "abliterated" build of a picture model.
- **One thing on the GPU at a time.** Making a picture or clip unloads the chat model first,
  and chat is refused with the reason until it is finished; the first message afterwards loads
  the chat model again. If a chat reply is still being written, the Studio says so and you
  try again when it is done. A Lab job blocks both.
- **Slow or large things say so.** A model or a size that is slow or heavy on this machine
  carries a warning where you choose it (LTX-2.5 and the 720p clip sizes do). The first result after chatting is slower
  than the rest, because the model has to load.
- Clips are WebM files (VP8, no sound), which play in the app, in a browser and on Android.
  To update the runtime, unpack a newer `sd-master-...-bin-win-cuda12-x64.zip` and
  `cudart-sd-bin-win-cu12-x64.zip` from its releases page into `tools\sd.cpp`; the build this
  was tested with is recorded in `docs/DECISIONS.md` D-026.

## ComfyUI

[ComfyUI](https://github.com/Comfy-Org/ComfyUI) is installed beside the Studio, for what the
Studio's form does not do: its own workflows, steps wired together by hand, models the Studio
does not list. It is the project's own Windows build, unpacked in `tools\ComfyUI`.

- **Start it:** Studio screen, "ComfyUI", Start, then Open. Or `saraswati comfyui start --open`.
  It opens at `http://127.0.0.1:8188`. A starter workflow, "Z-Image Turbo (Saraswati)", is in its
  list of workflows (the W key, or Workflows in its left bar): open it and press Run.
- **This computer only.** ComfyUI has no sign-in, so it never listens on your network and
  cannot be used from the phone. The Studio screen on the phone can start and stop it.
- **Offline by default.** Its page cannot reach the internet and its cloud nodes are off.
  `saraswati comfyui start --online` lifts that for one run, for example to let ComfyUI fetch
  the files a template asks for.
- **Models.** It looks in `%USERPROFILE%\.saraswati\models\comfyui` (its own; put files for
  ComfyUI there, in `diffusion_models`, `text_encoders`, `vae`, `loras`, `checkpoints`) and in
  the Studio's folder. The Studio's text encoders and VAEs work in ComfyUI as they are (use the
  "CLIPLoader (GGUF)" node for the encoders); the Studio's main model files are in a format of
  their own, which is why ComfyUI has its own Z-Image Turbo file.
- **The GPU.** Starting ComfyUI unloads the chat model. When you chat or use the Studio again,
  ComfyUI is asked to let go of its models and stays open; if it is in the middle of something,
  chat waits and says so. `saraswati comfyui stop` (or Stop on the Studio screen) closes it.
- **From a terminal:** `saraswati comfyui status`, and
  `tools\node\node.exe comfyui\run-workflow.mjs comfyui\workflows\z-image-turbo.api.json out.png`
  runs a workflow saved with ComfyUI's "Export (API)".
- **Update it:** unpack a newer `ComfyUI_windows_portable_nvidia.7z` over `tools\ComfyUI`. What
  you made, your workflows and your models are not in that folder, so they stay. The extension
  `custom_nodes\ComfyUI-GGUF` has to be copied back in (`docs/DECISIONS.md` D-028).

## Move large models to another drive

Model files live in `%USERPROFILE%\.saraswati\models` on C:. To free space there, a file can
live on another drive with a link left in its place, so nothing else has to change:

```powershell
# elevated PowerShell (creating file links needs it)
powershell -ExecutionPolicy Bypass -File scripts\move-model-files.ps1 -Files 'gguf\Qwen3.6-35B-A3B-UD-Q4_K_M.gguf'
# and back again
powershell -ExecutionPolicy Bypass -File scripts\move-model-files.ps1 -Back -Files 'gguf\Qwen3.6-35B-A3B-UD-Q4_K_M.gguf'
```

Each file is copied, the copy is checked against the original (SHA-256), and only then is the
original replaced by the link. A file that a program has open is left where it is.

There is no harm in keeping a model on D:, only a slower start: D: reads at about 1,190 MB/s
and C: at about 4,580 MB/s (measured with `winsat`), so a 22 GB model takes about 19 s to
load instead of about 5 s. Once loaded it runs at the same speed. The exception is Qwen4,
which reads its lookup table from the disk while it writes, so it stays on C:.

On D: now (`D:\Saraswati\models`): LTX-2.5's three files, Qwen3.6 35B and its abliterated build, 67 GB together. Removing a moved Studio model in the app deletes the file on D: as well as the link.
Removing a chat model that came from a file only takes it off the list: its file stays where
it is, on either drive, until you delete it.

## How it works (the tab)

The "How it works" tab explains the whole setup in plain words, with diagrams: the four
layers (page, server, model programs, hardware), what happens to a message from Enter to
answer, how a model writes one token at a time, what the graphics card, the memory and the disk
each hold (with live bars for this PC and three measured cases), how a picture is made out of
noise, how the parts take turns on the GPU, what tools may do, and a parts list.

## Where data lives

| What | Where |
|---|---|
| Conversations, settings, audit log, benchmarks | `%USERPROFILE%\.saraswati\saraswati.db` |
| MCP servers | `%USERPROFILE%\.saraswati\mcp.json` |
| GGUF files run by llama-server (Hugging Face downloads) | `%USERPROFILE%\.saraswati\models\gguf` |
| Hugging Face token, if you saved one | `%USERPROFILE%\.saraswati\.env` |
| Runtime logs and PID files | `%USERPROFILE%\.saraswati\logs`, `...\run` |
| Models made by the Lab (GGUF) | `%USERPROFILE%\.saraswati\models\gguf\lab` |
| Lab jobs: logs, adapters, leftovers of failed runs | `%USERPROFILE%\.saraswati\lab\jobs` |
| Base models the Lab downloaded | `%USERPROFILE%\.saraswati\lab\hf` |
| The Lab's Python environments and package cache | `lab\finetune\.venv`, `lab\heretic\.venv`, `tools\uv-cache`, `tools\uv-python` in this folder |
| Picture and clip models | `%USERPROFILE%\.saraswati\models\media` |
| Pictures and clips you made | `%USERPROFILE%\.saraswati\studio` |
| ComfyUI: what you made, uploads, saved workflows, settings | `%USERPROFILE%\.saraswati\comfyui` |
| Models only ComfyUI uses | `%USERPROFILE%\.saraswati\models\comfyui` |
| Models pulled through Ollama | `%USERPROFILE%\.ollama\models` |
| Files tools may write | `%USERPROFILE%\saraswati-workspace` |
| Runtimes (Ollama, llama.cpp, stable-diffusion.cpp, ComfyUI, Node, uv, llmfit) | `tools\` in this folder |
| The installed app | `%LOCALAPPDATA%\Programs\Saraswati` |

## Uninstall cleanly

1. Quit Saraswati from the tray, then `saraswati runtime stop` (Ollama, llama-server, the Studio runtime and ComfyUI).
2. Delete `%LOCALAPPDATA%\Programs\Saraswati` and the two "Saraswati" shortcuts (Desktop, Start menu).
3. Delete `%USERPROFILE%\.saraswati` (Saraswati's data) and, if you want the models gone too,
   `%USERPROFILE%\.ollama`.
4. Delete this project folder (it contains `tools\`) and `%USERPROFILE%\saraswati-workspace`.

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
