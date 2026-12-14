# Review of the Lab (v2), 2026-12-14

Independent read-only review of the job runner, both pipelines, the API, the Python scripts, acceptance checks 14-16 and D-021 to D-023. Nothing was built or run. No critical or high finding: I found no way for an API caller to run an arbitrary program, read or delete an arbitrary path, or make Heretic upload. 15 findings, most severe first.

**1. A job does not get the GPU to itself if a chat turn or benchmark is already under way** (medium, CONFIRMED on the code path; the GPU effect was not run)
`agent.rs:350` and `:497`, `bench.rs:364`, `lab_routes.rs:192`, `jobs.rs:470-494`. The busy check runs once, at the start of a turn, benchmark or compare. Later steps call `provider.chat` with no check, and starting a job neither cancels nor waits for them.
Scenario: a tool turn waits on an approval card (or a benchmark is between contexts); a fine-tune starts and unloads the model; the next step makes Ollama load it again beside the training run, outside the cap that was computed from the empty card. Fix: check `jobs::running` before every provider call, and have `jobs::start` refuse or cancel while turns are active.

**2. `kill_tree` picks children by parent pid only, so on Windows it can stop a program Saraswati did not start** (medium, CONFIRMED in code; needs a pid-reuse coincidence)
`runtime.rs:382-402`, `:411-417`; used by `jobs.rs:296-300` and every runtime stop. Windows keeps a dead parent's pid in its children and reuses pids. If the supervisor (or Ollama) gets a pid that a still-living unrelated process records as its parent, cancel kills that process and its descendants. Also `same_process_alive(pid, None)` is true for any process with that pid, so a record written without a start time (`jobs.rs:274`) can leave a job "running" for ever and aim cancel at a stranger. D-023's "identified by process id plus start time" holds for the supervisor only. Fix: take a child only if it started after its parent, or run steps in a Windows Job Object and terminate the job; treat a missing start time as not alive.

**3. Check 15 was loosened after it failed** (medium, CONFIRMED: `git diff a155eb1 746aeaf -- scripts/accept.sh`)
`accept.sh:636-644`. It required "Jupiter"; the modified model said "the Sun", later "Mercury </think> Mercury"; the check now passes on any non-empty answer (a new "answers got shorter" test was added). PROGRESS.md says so openly, but working rule 3 forbids weakening a check to pass, and a leaked `</think>` plus a wrong answer may be a real defect. Fix: keep a quality bar that a sound pipeline passes (for example the same question to the base GGUF and the modified one, no template tags in the reply, accuracy score within a margin), or record the change as a corrected check in DECISIONS.md.

**4. Job status is written as a whole row, read earlier, by three processes** (medium, CONFIRMED)
`store.rs:678-693`, `jobs.rs:273-281`, `:286-303`, `:368-378`, `:437-457`. (a) `set_progress` reads "running", cancel writes "cancelled", `set_progress` writes "running" back; the supervisor is killed and the job ends as "interrupted" with the "PC restarted" text. (b) Cancel of a job still "queued" finds no supervisor.json; `start` then writes "running" and the job runs although cancel answered "cancelled". (c) A supervisor that fails at once has its "failed" and reason overwritten by `start`. (d) The final write can replace a "cancelled" that landed after line 437. Fix: narrow statements such as `UPDATE jobs SET status=?2 WHERE id=?1 AND status IN ('queued','running')`, and update progress without touching status.

**5. If only the supervisor dies, its Python child keeps training and the GPU guard lifts** (medium, CONFIRMED: no job object, `jobs.rs:502-513`, `:167-194`)
Scenario: the supervisor is ended in Task Manager or crashes; `refresh` marks the job "interrupted"; chat loads a model and a second job can start while the orphan still holds the card. Fix: a kill-on-close Job Object for each step, or record the step's pid and check it in `refresh`.

**6. The API accepts any `base`, not only the three offered** (medium, CONFIRMED)
`lab.rs:634-636`, `:853-855`, `:403-408`, `:665`, `:872`. An unknown repository is assumed to be 6 GB and to need 6,000 MiB. Scenario: `{"base":"org/some-70B"}` passes the disk check and then downloads far more, breaking the 15% free-disk rule. The test also lets through local folders (`C:/models`, `../x`) and a leading `-` that Heretic's parser reads as an option (`run_heretic.py:149`; it only errors). Fix: accept the listed bases only, or ask the Hub for size and licence first and match `^[A-Za-z0-9][\w.-]*/[\w.-]+$`.

**7. Model licence and Heretic's figures are stored but never shown with the model** (medium, gap, CONFIRMED)
`jobs.rs:561-572` puts them in `models.notes.lab`; `routes.rs:453-487` (the model list) returns neither notes nor a licence for Lab models, so the Models screen has none; `lab rm` removes the only screen that shows them. For an unlisted base the licence is the text "see the model's page" (`lab.rs:666`, `:873`), and nothing checks licence terms before modifying. Fix: return `notes.lab` in the model row, show it on the Models screen, and fetch the licence from the Hub.

**8. A model name with a colon writes outside the Lab's models folder** (low, CONFIRMED by reading; Rust's `Path::join` replaces the base for a drive prefix)
`app.rs:487-491`, `lab.rs:410-420`, `:439`. Scenario: `{"name":"D:x"}` makes the output `D:x-Q8_0.gguf`, so llama-quantize writes a multi-GB file at the current folder of drive D and the model is registered with that path; `ab:cd` writes an NTFS alternate data stream. Fix: Lab names without `:` (or map it to `_` in the file name).

**9. Fine-tunes from the UI or CLI flags run no evaluation, and the adapter is not kept with the model** (low, gap, CONFIRMED)
`lab.rs:540`, `:565`; `train.py:151-156`, `:239-243`; no `eval_prompts` anywhere in `web/src/lab`. Only `--smoke` or a `--config` file gives prompts. The adapter stays in the job folder; `lab rm` deletes it while `notes.adapter` still points there (`lab.rs:494`, `:732`; `jobs.rs:308-320`). Fix: hold out a few dataset rows as eval prompts by default; move the adapter beside the GGUF.

**10. Two jobs can start together** (low, CONFIRMED in code)
`jobs.rs:221-230`: "is one running?" and `create_job` are separate steps, in several processes. Two near-simultaneous starts (UI and CLI) both pass, and with the same name both write one GGUF. Fix: one `INSERT ... WHERE NOT EXISTS (active job)` or a lock file.

**11. The busy guard blocks too much and fails open** (low, CONFIRMED)
`app.rs:377-382`. Chat is refused during `setup-*` jobs (a long download, no GPU) and for remote providers, with "is using the GPU"; a database error lets the load through. Fix: guard only on jobs past their GPU step and local providers; refuse on error.

**12. The free-memory reading can settle before Ollama has let go** (low, PLAUSIBLE)
`jobs.rs:581-605`, `app.rs:356-371`. Two equal readings 750 ms apart count as settled; Ollama's unload is asynchronous (and waits for a running request). Outcome: a spurious "another program is using the GPU", or a cap that is too small. Fix: wait until `loaded()` is empty, then sample.

**13. The memory cap is skipped with only a log line when the variable is missing** (low, CONFIRMED)
`saraswati_lab.py:79-82`. Both pipelines always set it after the GPU step, so this bites only if a plan changes or a script is run by hand. The cap covers PyTorch's allocator only (not the CUDA context). Fix: exit when `SARASWATI_JOB_ID` is set and the fraction is not.

**14. `read_log` edge cases** (low, CONFIRMED)
`jobs.rs:341-350`. A last line with no newline (process killed mid-line) is never handed out; a line longer than the window is cut mid-character and shows U+FFFD on both sides. CRLF is handled. Fix: hand out the tail once the job has ended; back up to a UTF-8 boundary.

**15. Small bugs** (low, CONFIRMED)
`crates/saraswati-cli/src/lab.rs:38` names `lab/finetune/example.json`, which does not exist. `ctx`, `max_steps`, `max_seq_length`, `lora_rank` and `eval_prompts` from the API have no upper bounds (`lab.rs:525-538`); `batch_size * grad_accum` can overflow (`lab.rs:661`). The "no upload" grep in check 15 sees only the last 150 log lines (`accept.sh:583`, `:629`). D-023 says the app, server and CLI "only read"; they also write status.

## Checked and fine

- Auth: every `/api/lab/*` route is behind the bearer token and the Host check (`routes.rs:111-123`); job ids are validated and looked up in the database; `remove` and `RemoveFiles` cannot leave the jobs folder.
- Datasets named over the API go through the read guard (`lab_routes.rs:47-57`); validation errors do not echo file contents.
- No shell anywhere: programs and arguments are fixed by code and passed as an argument vector; `preset`, `quant`, `quantization` and `tool` are whitelisted; `ImportGguf` paths are built by code.
- Heretic never uploads: `--model-action save` on the command line outranks environment and TOML; every other prompt raises `SystemExit`; the token variables are removed twice. `hf.rs` never puts the `.env` token into the process environment. Not cleared: `HF_TOKEN_PATH`, and "the Lab's HF folder holds no token" is assumed, not enforced (harmless while the action is fixed).
- A repository with custom code cannot run it: Heretic and Unsloth pass no trust flag and transformers refuses without a console on Windows (read in the installed packages).
- AGPL: `git ls-files lab` has no Heretic code or preset; presets are git-ignored and checksum-pinned. `run_heretic.py` imports Heretic in its own Python process, which meets the brief's wording.
- SQLite: WAL plus a 5 s busy timeout in every process (`store.rs:265-270`).
- App exit stops only llama-server and Ollama; a running job is untouched.
- The cap is applied in `train.py` and `run_heretic.py` before any model load; convert and quantize are CPU-only. The free-VRAM refusal is real (`jobs.rs:476-481`).
- Checks 14 and 16 test what the brief asks: fresh data folder, held-out prompts, base 0% against tuned 100%, then the GGUF through llama-server with the sign-off; missing environments FAIL, not SKIP.
- D-021 and D-022 match the code (pins, own GGUF export, the recorded 16-bit LoRA departure, pinned Heretic, no fork switch).
