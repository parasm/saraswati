# Saraswati web UI

The interface of Saraswati: chat, models (installed, recommended, and downloads from Hugging
Face), machine, tools, settings, and the Lab (fine-tuning and Heretic). React, Vite and
TypeScript, with hand-written CSS. It talks only to the Saraswati server's HTTP API under
`/api`; it has no backend of its own, and nothing in it is fetched from another host (fonts,
styles and scripts are all bundled, to fit the server's Content-Security-Policy). Hugging Face
is reached by the server, never by the page.

## Commands

Node 26 is unpacked in `tools/node` and is not on `PATH`. Put it there first:

- Git Bash: `export PATH="/c/Users/paras/hearth/tools/node:$PATH"`
- PowerShell: `$env:Path = "C:\Users\paras\hearth\tools\node;$env:Path"`

Then, in `web/`:

| Command | What it does |
|---|---|
| `npm install` | Installs the packages below. |
| `npm run dev` | Vite dev server on http://localhost:5173 with `/api` proxied to the Saraswati server. |
| `npm run build` | Type-checks, then writes the production build to `web/dist`. |
| `npm run lint` | `tsc --noEmit` over `src` and over `tests` (strict, with unused-code checks). There is no ESLint: the TypeScript 7 compiler is the linter, which avoids plugins that embed an older compiler API. |
| `npm run test:ui` | Builds, then runs the five end-to-end checks in `tests/ui.spec.ts`. |
| `npm run test:flows` | Builds, then runs the wider checks in `tests/flows.spec.ts` and the phone checks in `tests/phone.spec.ts`. |
| `npm run test:phone` | Builds, then runs only the phone checks (390x844, touch). |
| `npm run screenshots` | Builds, then saves one PNG per screen to `docs/screenshots/`, desktop and phone (`phone-*.png`). |
| `npm run test:lab-real` | Builds, then runs two REAL fine-tuning jobs through the Lab (about 3.5 minutes, GPU to itself). Not part of the other commands. |

### Development

1. Start the server in another terminal: `saraswati serve` (it prints
   `Saraswati is serving at http://127.0.0.1:7777/#token=...`).
2. `npm run dev`, then open `http://localhost:5173/#token=<the token from step 1>`.

The dev server proxies `/api` to `http://127.0.0.1:7777`. For a server on another port set
`SARASWATI_API`, for example `SARASWATI_API=http://127.0.0.1:7791 npm run dev`. The proxy
rewrites the `Host` header, because the server refuses requests addressed to a host it does not
listen on.

To work without touching your real conversations, give the server a throwaway data folder:
`SARASWATI_DATA_DIR=<temp folder> saraswati serve --port 7791`.

### Production

`npm run build` writes `web/dist`. The server serves that folder itself (it looks in
`SARASWATI_WEB_DIR`, then `web` next to the program, then `web/dist` in the project). The folder
is read when the server starts, so restart the server after the first build.

### Tests

The tests drive headless Chromium against the real server and a real, small model. They start
their own server from the test copy of the binary (`target/ui-test/v6/saraswati.exe`, or the one named by `SARASWATI_UI_BINARY`) on a free port with a temporary data folder
and a temporary sandbox folder for tool calls, and stop it afterwards. Nothing in your own data
folder is read or written. They need Ollama running with `qwen3.5:4b-q4_K_M` and
`qwen3.5:9b-q4_K_M` installed; they never pull or remove a model.

A Lab job needs the GPU for minutes to hours, and the first setup downloads several GB, so the
ordinary tests start none. The readiness panel reads the real `GET /api/lab/status` and the
dataset check calls the real `POST /api/lab/dataset/check` on files the test writes; jobs, logs
and results are played from `tests/lab-mocks.ts`, and the guard in `tests/fixtures.ts` stops any
start or compare request that is not answered there. The stand-in log is shaped like a real one:
loss lines glued to the end of a progress bar that redraws itself, and a piece that stops in the
middle of a line.

`npm run test:lab-real` is the exception, and runs only when asked for (it sets `LAB_REAL=1`,
which adds the `lab-real` project). It needs fine-tuning set up on this PC, the base model
`unsloth/Qwen3.5-0.8B` already downloaded, and nothing else on the GPU. In a throwaway data
folder it starts the built-in example from the Lab and checks the live view against the real
server (the step counter, loss points and the chart, the log following), that chat is refused
while the job holds the GPU, the result (the model added with its "fine-tuned" label, the habit
rates, the before and after answers), "Compare on your own prompt", and "Open in chat" with one
message. Then it starts a second job, cancels it during training, and deletes it from the
history. It saves the Lab screenshots that show real numbers (`lab-running`,
`lab-finetune-result`, `lab-finetune-samples`, `lab-history`, `phone-lab-job`); `npm run
screenshots` leaves those five alone. The models the jobs make are written to
`~/.saraswati/models/gguf/lab` as `ui-real-signoff-*.gguf` and `ui-real-cancel-*.gguf`; the test
deletes exactly those when it ends, and asks the server to unload its models.

Two kinds of tool call would act on the owner's real desktop: `launch_app` (starts a program)
and the Sauron launcher's actions. No test allows one. The cards for them are checked against
answers written in the test, and `tests/fixtures.ts` puts a guard on every page that stops an
"allow" for anything other than a file write in the sandbox (or Sauron's `sauron:reload`) before
it reaches the server, and fails the test.

The one browser the tests need is installed with `npx playwright install chromium --only-shell`.

The binary path, the environment-variable prefix and the "is serving at" line are three constants
at the top of `tests/backend.ts`.

Which tests make a model generate (and so need the GPU to themselves): all of `ui.spec.ts`, the
chat tests in `flows.spec.ts`, the phone test whose name ends in "(needs the model)", the first
test in `screenshots.spec.ts` and the second in `phone-screenshots.spec.ts`. The rest do not,
and can run while the GPU is busy:

```
npx playwright test --project=flows --grep "Hugging Face|without a model|Lab"
npx playwright test --project=phone --grep-invert "needs the model"
npx playwright test --project=screenshots --grep "Hugging Face|the Lab"
npx playwright test --project=phone-screenshots --grep "QR|the Lab"
```

The phone tests that look at the QR code start a second server with `serve --lan`, which also
listens on this PC's home-network address; the tests still talk to it over 127.0.0.1.

The Hugging Face tests search and list files on huggingface.co through the server. The one
download they make is of a file that is already in the download folder
(`unsloth/Qwen3.5-2B-GGUF`, `Qwen3.5-2B-Q4_K_M.gguf`), which the server answers with "already
downloaded"; the test refuses to click unless the file is marked as downloaded, and blocks any
other pull request.

`tests/ui.spec.ts` checks: a reply streams in and ends with its stats line; a tool call waits for
approval, runs when allowed and writes its file; a denied call shows as denied and writes
nothing; switching the model changes who answers next; the Models screen shows fit badges,
including one "fits on GPU" and one "won't fit". Small models are not deterministic, so each test
is retried once before it fails.

## Layout of the code

```
src/
  main.tsx            entry: reads the token, applies the saved look, mounts the app
  App.tsx             token screen, navigation, keyboard shortcuts, shortcut overlay
  lib/
    api.ts            fetch wrapper, bearer token, server-sent events over POST
    types.ts          the API's JSON shapes
    app.ts            app-wide state: models, look (theme, scale), routing, layout, live readings
    store.ts          a 30-line external store (useSyncExternalStore)
    markdown.ts       markdown-it and highlight.js set-up; raw HTML is switched off
    format.ts         sizes, durations, dates
  chat/               conversation list, thread, messages, tool cards, composer, pickers
    chatStore.ts      conversations and running turns; lives outside React so a reply keeps
                      streaming while another screen is open
  screens/            Models, Machine, Tools, Settings
  lab/                the Lab: readiness, the fine-tune and Heretic forms, job history,
                      a job's live view (step, loss chart, log) and its result
    LossChart.tsx     the loss line, drawn in plain SVG (no chart library)
    HuggingFace.tsx   search, file list, download form and progress (Models screen)
    jobs.ts           downloads and benchmarks; they keep running when the screen is left
  ui/                 icons (hand-drawn SVG), buttons, popover, dialog, toasts, sparkline
  styles/             tokens.css (colours, type, spacing), base, shell, chat, screens,
                      phone (everything specific to a phone-sized touch screen)
public/               favicon, web app manifest, home-screen icons (made from app/app-icon.png)
tests/
  backend.ts          starts and stops the private test server
  ui.spec.ts          the five required checks
  flows.spec.ts       wider checks (token screen, shortcuts, stop, edit, retry, settings,
                      Hugging Face, permissions, ...)
  lab.spec.ts         the Lab (part of `test:flows`); jobs are played from lab-mocks.ts
  lab-mocks.ts        stand-in Lab jobs, logs and results, in the server's shapes
  lab-real.spec.ts    two real fine-tuning jobs through the Lab; only with `npm run test:lab-real`
  run-lab-real.mjs    sets LAB_REAL=1 and runs that project
  phone.spec.ts       the phone layout: tab bar, list panel, options sheet, touch sizes,
                      send and approve by tap, the QR card
  screenshots.spec.ts the screenshot run (three tests; only the first needs a model)
  phone-screenshots.spec.ts  the phone-sized screenshots
```

Things worth knowing:

- **Scale.** Every size is in `rem`. The UI-scale setting only changes the root font size
  (75% to 300%). Media queries ignore the root font size, so the layout breakpoints are computed
  in `rem` in `lib/app.ts` (`useLayout`) and set as `data-layout` on `<html>`: `wide`, `medium`
  (navigation shrinks to icons) and `compact` (the conversation list becomes a drawer and panels
  stack). A 1920 px television at 300% is 40 rem wide and gets `compact`.
- **Phone.** Under 700 px of width `<html>` gets `data-phone="true"`: the navigation becomes a
  bottom tab bar, the conversation list a slide-over panel, and the three chat pickers one
  options sheet (the menus are the same components, shown in a sheet instead of popovers).
  `styles/phone.css` raises touch targets to 40 px or more (44 px for Allow and Deny), keeps
  input text at 16 px so iOS does not zoom, and shows the controls that otherwise appear on
  hover. The app's height follows `visualViewport` (`--app-height`), so the message box stays
  above the on-screen keyboard, and the tab bar hides while the keyboard is up.
- **Scale is per device.** The chosen scale is still saved to the server, and a browser that has
  never chosen one takes the server's. A browser that has chosen keeps its own, and no screen
  is ever scaled past the point where less than 22 rem of width would remain, so a television's
  300% cannot make a phone unusable.
- **Home screen.** `public/manifest.webmanifest` and the apple-touch-icon make "Add to Home
  Screen" open Saraswati full screen. On iOS an installed web app has its own storage, so it asks
  for the token once; pasting the whole link from Settings, "Use from your phone", works.
- **Theme.** Colours are CSS variables in `styles/tokens.css`, one block per theme, switched by
  `data-theme` on `<html>`.
- **Sizes are decimal gigabytes** (1 GB = 10^9 bytes), because the server's fit reports are
  ("10.9 GB needed, 12.5 GB usable"). One function, `gb()` in `lib/format.ts`, decides this.
- **Rendered markdown is safe by construction.** markdown-it runs with `html: false`, so HTML a
  model writes is shown as text; its link filter drops `javascript:` and similar addresses;
  images that are not inline `data:` images become plain links.
- **Approvals.** A tool call that is waiting for an answer comes from the server's list
  (`GET /api/approvals`, and `pending_approvals` on a conversation), so its card shows again after
  a reload and for a turn started on another device. The page asks for that list every 4 seconds.
- **Shortcuts.** `Ctrl+N` and `Ctrl+1..5` cannot be taken from a browser tab, so `Alt+N` and
  `Alt+1..5` do the same. In the desktop window both work.

## Dependencies

Runtime (bundled into `dist`):

| Package | Why it is here |
|---|---|
| `react`, `react-dom` | The view layer the brief asked for. |
| `markdown-it` | Turns model replies into HTML: CommonMark plus tables, with raw HTML off by default and a link filter built in. Writing a correct markdown parser by hand is not a sensible use of this project's time. |
| `highlight.js` | Syntax colours for code blocks. Only the core and 20 languages are imported, not the whole library. It produces class names only, so the colours come from our own theme variables. |
| `@fontsource-variable/atkinson-hyperlegible-next` | The interface and reading face. Designed for legibility at a distance and at low acuity, which suits a television across the room. |
| `@fontsource-variable/newsreader` | The serif used for headings and large figures. |
| `@fontsource-variable/jetbrains-mono` | Code, model names, paths and tool arguments. |

The font packages are data, not code: the build copies six `.woff2` files (Latin and Latin
Extended) out of them, about 225 KB in all, and nothing else.

Development only:

| Package | Why it is here |
|---|---|
| `vite`, `@vitejs/plugin-react` | Dev server with the API proxy, and the production build. |
| `typescript` | Type-checking and `npm run lint`. |
| `@playwright/test` | The end-to-end tests and the screenshot run. |
| `@types/react`, `@types/react-dom`, `@types/node` | Types for the above. |

Deliberately absent: a UI kit, a CSS framework, an icon package (the icons are about forty small
SVGs in `src/ui/icons.tsx`), a state library, a router, a data-fetching library, a date library,
and an HTML sanitiser (not needed while raw HTML stays off in `markdown-it`; add one if that ever
changes).
