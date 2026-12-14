# Hearth plan

The phases from `BRIEF.md` section 6 as checkboxes. Tick a box only when its evidence is in
`PROGRESS.md`. The definition of done is `scripts/accept.sh` (section 8).

## Phase 0: orient and scaffold
- [x] Detect OS, shell, graphical session, admin needs, installed tools
- [x] Git repo, workspace skeleton, `docs/` state files, `CLAUDE.md`
- [x] `scripts/accept.sh` with every section-8 check present (failing or skipped)
- [ ] Done when: empty workspace builds and `accept.sh v1` prints one line per check

## Phase 1: profile the machine
- [ ] Measure CPU, RAM, GPUs, GPU processes, disks, OS, session
- [ ] Cross-check with `llmfit`
- [ ] `hearth probe [--json]` in `hearth-core`
- [ ] `docs/HARDWARE_REPORT.md` with a plain-English verdict
- [ ] Done when: `hearth probe --json` agrees with the system tools

## Phase 2: survey the landscape and choose models
- [ ] `docs/LANDSCAPE.md`: runtimes, quantization, runtime levers, model families
- [ ] `docs/MODEL_PLAN.md`: three to five models with role, quant, size, context, VRAM, licence
- [ ] Done when: every planned model has a fit calculation and the total is within 60 GB

## Phase 3: runtime, models, benchmarks
- [ ] Install Ollama at user level (no existing install found on this PC)
- [ ] Context length chosen per model; test `OLLAMA_KV_CACHE_TYPE=q8_0`
- [ ] llama.cpp CUDA build: `llama-server`, `llama-quantize`, HF-to-GGUF converter
- [ ] Pull the planned models
- [ ] Benchmark each model; results in SQLite and `docs/BENCHMARKS.md`
- [ ] Done when: `BENCHMARKS.md` has measured numbers for every model and a default per role

## Phase 4: core, server and CLI
- [ ] `hearth doctor | probe | models (list|recommend|pull|rm|import|bench) | chat | serve`
- [ ] Streaming chat with cancellation; thinking kept separate and switchable
- [ ] SQLite store: conversations, messages, tool calls, settings, benchmarks, jobs
- [ ] Context accounting with visible trimming
- [ ] `models import` for local GGUFs
- [ ] `hearth-server`: REST + SSE on 127.0.0.1, token auth, serves the built UI
- [ ] Done when: unit + integration tests pass and `hearth chat` streams from the GPU

## Phase 5: tools, permissions, MCP, Sauron
- [ ] Permission tiers (Auto / Ask / Never) with canonicalized paths and command parsing
- [ ] Built-in tools: read_file, list_dir, search_files, write_file, run_command, open, web_fetch, system_status
- [ ] Agent loop: native tool calls, schema validation, one repair attempt, step cap, repeat detection, cancel
- [ ] Audit log
- [ ] MCP client (stdio + streamable HTTP) via `rmcp`, `mcp.json`, test server in repo
- [ ] `docs/SAURON.md` and `bridges/sauron` MCP bridge
- [ ] Done when: tool, permission, injection, MCP and Sauron checks pass through the CLI

## Phase 6: the UI
- [ ] Chat screen
- [ ] Models screen
- [ ] Machine screen
- [ ] Tools screen
- [ ] Settings screen
- [ ] Tauri shell (window, tray, launcher entry)
- [ ] Headless-browser tests and screenshots in `docs/screenshots/`
- [ ] Done when: `scripts/accept.sh v1` exits 0

## v1 gate
- [ ] Reviewer subagent compares code with the brief; correctness gaps fixed
- [ ] Commit and tag `v1`

## Phase 7: Lab (v2)
- [ ] Job runner, exclusive-GPU step, GPU memory cap
- [ ] Fine-tune pipeline (QLoRA with Unsloth) and smoke test
- [ ] Heretic pipeline and smoke test
- [ ] Lab UI
- [ ] Done when: `scripts/accept.sh all` exits 0, or remaining checks are reported with a plan

## Phase 8: wrap up
- [ ] `README.md`
- [ ] `docs/ARCHITECTURE.md`
- [ ] `docs/FINAL_REPORT.md`
