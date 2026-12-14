# Architecture

One page. Decisions and their reasons are in `DECISIONS.md`; the assignment is `BRIEF.md`.

```
                       ┌──────────────── one UI, two ways in ────────────────┐
  saraswati (CLI)         │  browser at http://127.0.0.1:7777      Saraswati.exe   │
  doctor, probe,       │  (phone on the Wi-Fi, if switched on)  (Tauri shell:│
  models, chat,        │                                         window+tray)│
  bench, serve, ...    └───────────────┬─────────────────────────────┬───────┘
        │                              │ HTTP + SSE, bearer token    │ runs the
        │                     ┌────────▼─────────────────────────────▼──┐ server
        │                     │ saraswati-server: REST + SSE, serves web/  │ in-process
        │                     └────────┬─────────────────────────────────┘
        └──────────────┬───────────────┘
                ┌──────▼───────────────────────────────────────────────────────┐
                │ saraswati-core (all logic)                                      │
                │  agent ── permissions ── tools ── mcp (rmcp client)          │
                │    │          │            │         ├─ any MCP server       │
                │    │          │            │         └─ bridges/sauron       │
                │  providers  store (SQLite) audit    catalog  bench  probe    │
                │    ├─ Ollama (native API)           runtime (start/stop)     │
                │    └─ OpenAI-compatible (llama-server, others)               │
                └──────┬─────────────────────────────┬──────────────────────────┘
                       │                             │
             tools/ollama (127.0.0.1:11434)   tools/llama.cpp llama-server (127.0.0.1:8181)
                       └──────────── RTX 5060 Ti 16 GB, one model at a time ───┘
             tools/sd.cpp sd-server (127.0.0.1:8282): pictures and clips, takes the GPU in turn
```

## Pieces

| Path | What it is |
|---|---|
| `crates/saraswati-core` | Library with everything that matters. No UI code. |
| `crates/saraswati-server` | axum server over core: JSON routes, server-sent events for turns, pulls and benchmarks; serves the built web UI. A library, so the CLI and the shell run it in-process. |
| `crates/saraswati-cli` | The `saraswati` binary. Every feature is reachable here, which is what makes the build checkable without a screen. |
| `web/` | React + Vite + TypeScript. Talks only to `saraswati-server`. All assets bundled. |
| `app/` | Tauri 2 shell: a native window and tray icon pointed at the local server. Separate Cargo workspace. |
| `bridges/sauron` | MCP server (stdio) that turns Sauron's `sauron://` deeplinks into tools. |
| `crates/saraswati-mcp-test` | Tiny MCP server for the acceptance check. |
| `lab/` | Python via uv, one pinned environment per tool: `finetune/` (Unsloth) and `heretic/`. Scripts only; no logic the Rust side depends on beyond their result files. |
| `scripts/` | `accept.sh` (definition of done), `release.ps1` (build, install, shortcuts, push), `admin-lan.ps1` (the one elevated step: a firewall rule for phone access), `move-model-files.ps1` (moves model files to another drive and leaves links). |

Inside `saraswati-core`, by file: `agent.rs` (the loop), `permissions.rs` and `direct.rs` (the
safety boundary and the no-shell command checker), `tools.rs` and `apps.rs` (built-in tools,
including listing and starting installed applications), `mcp.rs`, `providers/`, `runtime.rs`,
`hf.rs` (Hugging Face search and verified downloads; download-only), `catalog.rs` (fit
verdicts), `bench.rs` and `bench_agent.rs`, `probe.rs`, `store.rs`, `settings.rs`.

Installed layout (`release.ps1`): `%LOCALAPPDATA%\Programs\Saraswati\Saraswati.exe` is the app,
`bin\saraswati.exe` beneath it is the command-line tool, `web\` is the UI (D-018).

## A chat turn

1. The front end posts the message. `agent::run_turn` stores it and builds the prompt from
   the stored history: system prompt, then messages, trimmed to fit the model's context
   (whole old turns are left out first; the event stream says so).
2. The provider streams thinking, text and tool calls. Thinking is kept separate and is not
   sent back on later turns.
3. For each tool call: is the tool switched on for this conversation, do the arguments match
   its JSON Schema (one repair attempt, then the failure is shown), was the same call already
   made this turn, and which **tier** is this exact call?
4. Auto runs. Ask waits for a person (approval card, CLI prompt or a flag); no answer in time
   is a deny. Never is refused, whatever was approved.
5. The result goes back to the model marked as data, and every decision is written to the
   audit table. At most eight steps per turn by default.

## The safety boundary

The model is untrusted; `permissions.rs` decides. Paths are canonicalized (links resolved)
before they are compared with the allowed folders. Commands never go through a shell: `run_command` starts one program from a list the owner
controls, with literal arguments, and every argument must resolve inside the allowed folders.
Credentials, elevation, package and service managers, disk, boot and power commands,
listeners, and Saraswati's own data are refused in code, not by asking the model nicely.
Starting an application is Ask-tier, remembered per application, and takes at most one web
address or one document, never free-form arguments.
MCP and Sauron tools are Ask-tier until one is marked "always allow". The server binds
127.0.0.1, plus this PC's own local-network address and the Tailscale address only if their
switches are on (both off by default; never every interface), needs a token
on every API call, checks the `Host` header, and sends no CORS headers.

## The Lab

A Lab job (fine-tune, Heretic, or setting up one of their Python environments) is a list of
steps run by a separate, detached `saraswati lab supervise` process, so it survives closing
the app. The app, the server and the CLI only read its row in SQLite and its log file.

```
 Lab screen / saraswati lab ...
        │ lab.rs builds the plan and writes config + dataset into the job folder
        ▼
 saraswati lab supervise <id>   (jobs.rs; one job at a time)
   1 gpu       unload Saraswati's chat models, check free memory, set the job's cap
   2 train     lab/finetune/.venv python train.py      │ or: modify  lab/heretic/.venv
               (Unsloth LoRA, before/after answers)    │     python run_heretic.py
   3 convert   llama.cpp convert_hf_to_gguf.py  →  4 quantize  llama-quantize.exe
   5 tidy      remove the large intermediates   →  6 import    register with llama-server,
                                                               labelled fine-tuned / modified
```

While a job runs, chat refuses to load a model and says why. A job whose supervisor is gone
(restart, or stopped from outside) is shown as interrupted. Heretic is AGPL: it is only ever
started as a separate program, and none of its files are in this repository.

## The Studio

Pictures and clips come from a third runtime, stable-diffusion.cpp's `sd-server`
(`tools/sd.cpp`, 127.0.0.1:8282, started on demand, a fresh key each start). `studio.rs` holds
the list of models (files, sizes, licences, measured speeds, and a warning for anything slow
here), downloads their files through the Hugging Face code, and runs one generation at a
time: a row in the `generations` table, a request to `sd-server`'s job API, progress polled
into the row, the result written to `~/.saraswati/studio`. The page asks the API how it is
going and fetches the finished file with the token.

The GPU is handed over explicitly. A generation unloads the chat models and refuses if one is
still answering; while it runs, chat and Lab jobs are refused with the reason; a chat request
stops an idle `sd-server`. A generation whose runner stops writing (the app was closed) is
marked interrupted after a minute.

## ComfyUI

ComfyUI (`tools/ComfyUI`, its own Python, 127.0.0.1:8188, offline unless asked) is a fourth
runtime that Saraswati starts and stops but does not sit in front of: a person uses ComfyUI's
own page. `comfyui.rs` writes the file that points it at the model folders, copies in a
starter workflow, keeps its output, input and settings under `~/.saraswati/comfyui`, and asks
it to unload its models when chat or the Studio needs the GPU. It is never interrupted while
it works, and never listens beyond this computer, because it has no sign-in.

## The "How it works" tab

`web/src/guide/GuideScreen.tsx` is a reading page inside the app: nine short sections with
diagrams built from HTML boxes and bars plus a little inline SVG (no drawing library), so
they wrap on a phone. It has no server code of its own. Its "Right now on this PC" bars read
the same `/machine/live` data as the Machine screen; the three worked cases are figures
measured on this PC (BENCHMARKS.md, D-026, D-027). `web/tests/guide.spec.ts` checks the
sections, the live figures and the phone layout, and writes its screenshots.

## Abliterated builds

A catalog entry may carry a `label` ("abliterated"). For a model registered from a file the
label is stored with it; for one pulled through Ollama, which stores none, lists fill it in
from the catalog (`catalog::label_for`). The label is shown beside the name wherever models
are listed. Nothing else treats such a model differently: the permission layer never trusted
any model (D-029).

## Model files on another drive

A model file may be a file link to another drive (`scripts/move-model-files.ps1`). Every
runtime opens the link like the file. The Studio's remove follows the link and deletes what
it points at, if it has the same file name.

## State

Everything Saraswati owns is in `~/.saraswati`: `saraswati.db` (conversations, messages, audit,
settings, per-model defaults, benchmarks, jobs, generations), `mcp.json`, `models/gguf` (with `lab/` for
models the Lab made), `models/media` (picture and clip models), `studio` (what the Studio made), `lab/jobs` (one folder per job: plan, log, adapter), `lab/hf` (base
models the Lab downloaded), logs, PID files.
Model weights pulled through Ollama are in `~/.ollama`. The runtimes are unpacked archives in
the repo's `tools/` folder. Nothing is installed system-wide.

## Runtimes

One trait (`providers::Provider`) over streaming chat with tool calls. Ollama's adapter uses
its native API (pulls, loaded-model state, per-request context). The OpenAI-compatible
adapter covers llama.cpp's `llama-server` and anything else that speaks that API. Saraswati
starts llama-server on demand with the flags a model was imported with (for example
`--n-cpu-moe` for a mixture-of-experts model), and keeps one model on the GPU at a time.
Measured speeds, memory and tool-calling scores for every installed model are in
`BENCHMARKS.md`.
