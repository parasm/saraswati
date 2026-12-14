# Sauron: what it is and how Hearth talks to it

Written from reading the source at `C:\Users\paras\sauron` on 2026-12-13 (`README.md`,
`src/main.rs`, `src/platform/deeplink.rs`, `src/platform/paths.rs`, `src/app.rs`
`handle_deeplink` / `run_by_id`, `src/providers/{system,gaming,windows,web}.rs`). Nothing in
Sauron was edited, and its running instance was not restarted.

## What it is

A keyboard-first launcher for Windows (Raycast/Alfred style), written in Rust with
eframe/egui. One ~14 MB executable, no admin rights, local only. It is **not** the voice or
media-control stack the brief guessed at, and there is no `~/media-center-build/` on this boot.

- Source: `C:\Users\paras\sauron` (git repo, nothing committed yet).
- Installed copy: `%LOCALAPPDATA%\Programs\Sauron\sauron.exe`, started at login from the HKCU
  Run key with `--hidden`. It was running during this build (pid 19404 at probe time).
- Data: `%APPDATA%\Sauron\` (`config.toml`, `automations.json`, `frecency.json`,
  `sauron.log`, snippets, the encrypted clipboard store).
- Depends on: Windows 10 21H2+ / 11, nothing else at run time.

## How it is invoked from outside

Sauron has **no HTTP API, no stdout CLI and is not an MCP server**. Its one external entry
point is the `sauron://` deeplink, registered per user under `HKCU\Software\Classes\sauron`:

```
sauron.exe --deeplink "sauron://..."
```

A second `sauron.exe` started this way does not open a window. It writes the URL to
`%APPDATA%\Sauron\pending-deeplink.txt` and exits; the running instance polls for that file,
deletes it and handles the link (logging `deeplink received` to `sauron.log`). So a hand-off
can be confirmed without looking at the screen: the pending file disappears.

| Link | Effect |
|---|---|
| `sauron://open` | Summons the Eye (the launcher window) |
| `sauron://search?q=<text>` | Summons the Eye with `<text>` typed |
| `sauron://settings[/<tab>]` | Opens Settings (appearance, shortcuts, quicklinks, widgets, general) |
| `sauron://run/<item id>` | Runs a root item's primary action |

`run/<id>` details that matter for safety (from `run_by_id`):

- Items flagged `confirm` (Sign Out, Restart, Shut Down, Empty Recycle Bin) are **not** run.
  Sauron opens the Eye with the title typed and waits for the person.
- Every other item runs immediately, with no prompt.
- An unknown id shows the Eye with a "can't find" toast.

The other flags in `main.rs` (`--query`, `--settings`, `--view`, `--ask`, `--run`, `--snapshot`,
`--demo`) are dev aids for a fresh instance and do nothing useful while the installed copy
holds the single-instance lock.

## Item ids, and which change things

Ids are stable strings built in `src/providers/`. Sauron gives no way to *list* its live
catalog from outside, so the bridge carries a fixed table of the built-in ids below and does
not guess at dynamic ones (`app:<AppUserModelId>`, `ql:<key>`, `file:<path>`, automations).

| Id | Action | Kind |
|---|---|---|
| `sauron:reload` | Reload `config.toml` | Harmless, no window; used by the acceptance check |
| `view:clipboard`, `view:snippets`, `view:windows`, `view:files`, `view:ai`, `view:perf` | Open a Sauron view | Shows UI only |
| `sauron:settings`, `sauron:config`, `sauron:folder` | Open Settings / config file / data folder | Shows UI only |
| `set:<page>` (settings, display, sound, bluetooth, wifi, network, apps, defaultapps, personalization, power, update, storage, notifications, nightlight, mouse, keyboard, privacy, about) | Open a Windows Settings page | Shows UI only |
| `sys:openbin` | Open the Recycle Bin | Shows UI only |
| `gaming:close` | Open the Close Background Apps **preview** | Shows UI only (closing needs a key press in Sauron) |
| `sys:darkmode` | Toggle Windows dark mode | Changes a setting (reversible) |
| `gaming:night` | Toggle Night Mode (gamma) | Changes display (reversible) |
| `gaming:mouse`, `gaming:mouse-restore` | Apply / restore mouse profile | Changes a setting (reversible) |
| `gaming:brightness:<25|50|75|100>` | Hardware brightness | Changes display |
| `wm:<layout>` | Arrange the foreground window | Moves a window |
| `desk:next`, `desk:prev`, `desk:new`, `desk:close` | Virtual desktops | Changes desktop state |
| `sys:lock` | Lock the PC | Ends the interactive session until unlock |
| `sys:sleep`, `sys:hibernate` | Power state | **Power command** |
| `sys:signout`, `sys:restart`, `sys:shutdown`, `sys:emptybin` | Session / power / delete | **Destructive** (Sauron itself asks first) |
| `sauron:quit` | Quit Sauron | **Stops the user's running service** |

Sauron has no read-only "query" actions: it never returns data to the caller. The only
read-only things the bridge can offer are its own: whether Sauron is installed and running,
and the table above.

## How Hearth integrates (the thinnest route)

`bridges/sauron` is a small MCP server (stdio) that Hearth registers like any other MCP
server. It shells out to the installed `sauron.exe --deeplink ...` and never touches Sauron's
code, config or process.

Tools it exposes:

| Tool | What it does | Hearth tier |
|---|---|---|
| `status` | Is Sauron installed and running; paths; version if readable | Ask (MCP default), read-only |
| `list_actions` | The table above, minus the blocked ids | Ask, read-only |
| `run_action {id}` | `sauron://run/<id>` for an id in the table | Ask |
| `search {query}` | `sauron://search?q=` (shows the Eye) | Ask |
| `open` | `sauron://open` (shows the Eye) | Ask |

Hard-blocked in the bridge itself, whatever the model or the approval says, in line with the
brief's "Never" tier (power commands, and not stopping the user's services): `sys:sleep`,
`sys:hibernate`, `sys:signout`, `sys:restart`, `sys:shutdown`, `sys:emptybin`, `sauron:quit`.
Ids outside the table are refused too, so a model cannot launch arbitrary apps through
`app:` ids or open arbitrary quicklink URLs by this route.

Every Sauron tool starts in the Ask tier, as the brief requires, until a specific one is
marked "always allow".

## Limits to know about

- Almost every action is visible on the screen. That is the nature of a launcher.
- Success means "the running Sauron accepted the link" (pending file consumed). Sauron does
  not report whether the action itself worked.
- If Sauron is not running, `--deeplink` would start a new visible instance. The bridge
  checks for the running process first and refuses instead of starting one.

## As built (2026-12-14)

- `bridges/sauron` builds `hearth-sauron-bridge` (four source files, 25 unit tests). Hearth
  finds it next to its own executable and registers it as the built-in MCP server `sauron`,
  so its tools appear as `sauron__status`, `sauron__list_actions`, `sauron__run_action`,
  `sauron__search` and `sauron__open`, all in the Ask tier.
- `list_actions` returns 73 runnable ids. The 30 `wm:` layout ids were read from Sauron's
  source (read only). Each line is `id | kind | what it does`; the kinds are harmless,
  shows-ui, changes-setting, changes-display, moves-window, changes-desktop and locks-pc.
- Checked for real, once per run of acceptance check 11: `sauron:reload` was accepted by the
  running Sauron (the hand-off file was consumed, `sauron.log` gained `deeplink received`,
  and the process id did not change, so Sauron was not restarted).
- The bridge refuses blocked and unknown ids before it starts any process. If Sauron is not
  running it refuses instead of starting one.

### One side effect to know about (a Sauron behaviour, not changed here)

Every `sauron.exe --deeplink ...` start **re-creates `%APPDATA%\Sauron\sauron.log`**: the
short-lived second process opens the log for writing before it hands the link over, which
truncates the file the running instance is logging to. So each bridge call (and each
`sauron://` link clicked anywhere else) wipes Sauron's earlier log lines. Nothing else is
affected. The fix belongs in Sauron (hand the link over before logging starts, or open the
log in append mode); it is on the needs-me list because Sauron's code is not Hearth's to edit.
