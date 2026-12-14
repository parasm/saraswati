# Saraswati

Local-LLM desktop app: probe the machine, run models (Ollama, llama.cpp), chat, tools behind a
permission layer, a Lab, and a Studio (pictures and clips, stable-diffusion.cpp). The assignment is `BRIEF.md`. State lives in `docs/`:
`PLAN.md` (checkboxes), `PROGRESS.md` (append-only log, "Resume here" at the top),
`DECISIONS.md` (choices and sources).

## Commands

Run from the repo root. In PowerShell, prepend Rust first: `$env:Path = "$HOME\.cargo\bin;$env:Path"`.

- Build: `cargo build --release --workspace`
- Test: `cargo test --workspace`
- Lint: `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`
- Accept: `.\scripts\accept.ps1 v1` (or `all`, or check names such as `build probe`)

## Gotchas on this machine

- This machine is **Windows 10 Pro 22H2** and that is its only OS. See `docs/DECISIONS.md` D-001.
- `bash` on PATH is the WSL launcher with no distro. Use Git Bash
  (`C:\Program Files\Git\bin\bash.exe`) or `scripts\accept.ps1`.
- `python` on PATH is the Microsoft Store stub (0 bytes). Python comes from uv environments only.
- User-level tools (node, uv, ollama, llama.cpp, sd.cpp, llmfit) are unpacked in `tools/` (git-ignored);
  `scripts/env.sh` puts them on PATH.
- Sauron (`C:\Users\paras\sauron`, installed copy running) must not be edited or restarted.
- PowerShell's execution policy is the Windows default (scripts blocked). The owner runs the
  `.cmd` wrappers in `scripts\` (`release.cmd`, `accept.cmd`, `admin-lan.cmd`), or
  `powershell -ExecutionPolicy Bypass -File <script>`. Don't change the policy.
- Never screen-capture the desktop to check UI. Use headless-browser screenshots of Saraswati's own pages.
- Git identity is repo-local (`docs/DECISIONS.md` D-004).

## More commands

- Release to prod (build everything, install to `%LOCALAPPDATA%\Programs\Saraswati`, refresh the
  Desktop and Start-menu shortcuts, `git push` if a remote exists): `.\scripts\release.ps1`
  (`-Launch`, `-NoBuild`, `-NoPush`). Finish any prod build with it.
- Server and UI: `saraswati serve` prints `http://127.0.0.1:7777/#token=...`. Web UI: `web/`
  (`npm run build`, `npm run test:ui`). Shell: `app/` (`npm run build`), a separate Cargo
  workspace with its own target folder.
- Phone on the same Wi-Fi: `saraswati config lan on` (or `serve --lan`), firewall rule via
  `scripts\admin-lan.ps1` (elevated, run by the owner). Hugging Face: `saraswati hf search|files|pull|token`.
- One tool call through the permission layer, no model: `saraswati tool call <name> --args '<json>' --approve allow`.

## More gotchas

- Saraswati's data is `~/.saraswati` (database, mcp.json, models/gguf, logs, PID files). Tests and
  `accept.sh` use `SARASWATI_DATA_DIR` pointing at throwaway folders under `target/accept/tmp`.
- A running `saraswati.exe` locks `target\release\saraswati.exe` on Windows: stop `saraswati serve`
  before rebuilding, or run a copy.
- Runtimes are unpacked archives in `tools/` started by `saraswati runtime start`; Saraswati only
  stops processes it started (PID files in `~/.saraswati/run`).
- One model at a time: using a llama.cpp model unloads Ollama's, and the other way round.
- Studio (`saraswati studio ...`, `studio.rs`, `web/src/studio`): `sd-server` from `tools/sd.cpp` on
  127.0.0.1:8282, started on demand, key in `~/.saraswati/run/sdcpp.key`. Model files are in
  `~/.saraswati/models/media/{diffusion_models,text_encoders,vae}`; results in `~/.saraswati/studio`.
  A generation unloads chat models first and chat is refused until it ends; using chat stops
  `sd-server`. Its releases are one per commit: the tested one is pinned in `docs/DECISIONS.md` D-026.
- `scripts/accept.sh studio` makes a real picture and a real one-second clip (about 2 minutes).
- ComfyUI (`saraswati comfyui ...`, `comfyui.rs`, `comfyui/`): the portable build in `tools/ComfyUI`
  with its own Python (the one exception to "Python only in uv environments", D-028) plus the
  ComfyUI-GGUF extension. Loopback only, never proxied, `--offline` by default. Its data is in
  `~/.saraswati/comfyui`, its own models in `~/.saraswati/models/comfyui`. Never click "Open" from
  a test: it opens a browser on the real desktop.
- The default chat models are the abliterated builds (D-029): `huihui_ai/gemma-4-abliterated:12b-qat`
  is the default. The publishers' builds stay installed. Don't remove either without being asked.
- Large, seldom used model files live on `D:\Saraswati\models` behind file links
  (`scripts/move-model-files.ps1`, needs elevation). Keep Qwen4 on C:: it reads from disk while it writes.
- Some Hugging Face files download slowly over one connection. Don't pre-size a file and write
  into the middle of it on NTFS (Windows zero-fills up to the offset): download pieces as
  separate files and join them, then check the SHA-256.
- "How it works" (`web/src/guide`) states measured figures: when a default model or a
  measurement changes, change the page too.
- Lab (`saraswati lab ...`, `lab/`, `jobs.rs`, `lab.rs`): a job runs under a detached
  `saraswati lab supervise` process, which keeps `target\release\saraswati.exe` locked until it
  ends. Don't rebuild during a job. Python lives only in `lab/*/.venv` (uv, pinned and locked);
  uv needs `UV_CACHE_DIR=tools/uv-cache` and `UV_PYTHON_INSTALL_DIR=tools/uv-python` when run by hand.
- Heretic is AGPL: never copy its code or preset files into the repo (they are fetched into the
  git-ignored `lab/heretic/presets`). Its pinned version is `heretic-llm==2.1.0`.
- Every `sauron.exe --deeplink` call truncates Sauron's own log (see `docs/SAURON.md`).
