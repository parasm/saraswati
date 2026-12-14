# Hearth

Local-LLM desktop app: probe the machine, run models (Ollama, llama.cpp), chat, tools behind a
permission layer, and a Lab. The assignment is `BRIEF.md`. State lives in `docs/`:
`PLAN.md` (checkboxes), `PROGRESS.md` (append-only log, "Resume here" at the top),
`DECISIONS.md` (choices and sources).

## Commands

Run from the repo root. In PowerShell, prepend Rust first: `$env:Path = "$HOME\.cargo\bin;$env:Path"`.

- Build: `cargo build --release --workspace`
- Test: `cargo test --workspace`
- Lint: `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`
- Accept: `.\scripts\accept.ps1 v1` (or `all`, or check names such as `build probe`)

## Gotchas on this machine

- This is **Windows 10 Pro**, not the Ubuntu the brief expected. See `docs/DECISIONS.md` D-001.
- `bash` on PATH is the WSL launcher with no distro. Use Git Bash
  (`C:\Program Files\Git\bin\bash.exe`) or `scripts\accept.ps1`.
- `python` on PATH is the Microsoft Store stub (0 bytes). Python comes from uv environments only.
- User-level tools (node, uv, ollama, llama.cpp, llmfit) are unpacked in `tools/` (git-ignored);
  `scripts/env.sh` puts them on PATH.
- Sauron (`C:\Users\paras\sauron`, installed copy running) must not be edited or restarted.
- Never screen-capture the desktop to check UI. Use headless-browser screenshots of Hearth's own pages.
- Git identity is repo-local (`docs/DECISIONS.md` D-004).
