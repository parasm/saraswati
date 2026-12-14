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
