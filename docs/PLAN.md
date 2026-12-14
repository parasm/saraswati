# Saraswati plan

The phases from `BRIEF.md` section 6 as checkboxes. Tick a box only when its evidence is in
`PROGRESS.md`. The definition of done is `scripts/accept.sh` (section 8).

## Phase 0: orient and scaffold
- [x] Detect OS, shell, graphical session, admin needs, installed tools
- [x] Git repo, workspace skeleton, `docs/` state files, `CLAUDE.md`
- [x] `scripts/accept.sh` with every section-8 check present (failing or skipped)
- [x] Done when: empty workspace builds and `accept.sh v1` prints one line per check

## Phase 1: profile the machine
- [x] Measure CPU, RAM, GPUs, GPU processes, disks, OS, session
- [x] Cross-check with `llmfit`
- [x] `saraswati probe [--json]` in `saraswati-core`
- [x] `docs/HARDWARE_REPORT.md` with a plain-English verdict
- [x] Done when: `saraswati probe --json` agrees with the system tools

## Phase 2: survey the landscape and choose models
- [x] `docs/LANDSCAPE.md`: runtimes, quantization, runtime levers, model families
- [x] `docs/MODEL_PLAN.md`: three to five models with role, quant, size, context, VRAM, licence
- [x] Done when: every planned model has a fit calculation and the total is within 60 GB

## Phase 3: runtime, models, benchmarks
- [x] Install Ollama at user level (no existing install found on this PC)
- [x] Context length chosen per model (KV cache q8_0 comparison: see BENCHMARKS.md)
- [x] llama.cpp CUDA build: `llama-server`, `llama-quantize`, HF-to-GGUF converter
- [x] Pull the planned models
- [x] Benchmark each model; results in SQLite and `docs/BENCHMARKS.md`
- [x] Done when: `BENCHMARKS.md` has measured numbers for every model and a default per role

## Phase 4: core, server and CLI
- [x] `saraswati doctor | probe | models (list|recommend|pull|rm|import|bench) | chat | serve`
- [x] Streaming chat with cancellation; thinking kept separate and switchable
- [x] SQLite store: conversations, messages, tool calls, settings, benchmarks, jobs
- [x] Context accounting with visible trimming
- [x] `models import` for local GGUFs
- [x] `saraswati-server`: REST + SSE on 127.0.0.1, token auth, serves the built UI
- [x] Done when: unit + integration tests pass and `saraswati chat` streams from the GPU

## Phase 5: tools, permissions, MCP, Sauron
- [x] Permission tiers (Auto / Ask / Never) with canonicalized paths and command parsing
- [x] Built-in tools: read_file, list_dir, search_files, write_file, run_command, open, web_fetch, system_status
- [x] Agent loop: native tool calls, schema validation, one repair attempt, step cap, repeat detection, cancel
- [x] Audit log
- [x] MCP client (stdio + streamable HTTP) via `rmcp`, `mcp.json`, test server in repo
- [x] `docs/SAURON.md` and `bridges/sauron` MCP bridge
- [x] Done when: tool, permission, injection, MCP and Sauron checks pass through the CLI

## Phase 6: the UI
- [x] Chat screen
- [x] Models screen
- [x] Machine screen
- [x] Tools screen
- [x] Settings screen
- [x] Tauri shell (window, tray, launcher entry)
- [x] Headless-browser tests and screenshots in `docs/screenshots/`
- [x] Done when: `scripts/accept.sh v1` exits 0

## v1 gate
- [x] Reviewer subagent compares code with the brief; correctness gaps fixed (`docs/REVIEW_v1.md`, DECISIONS D-012, D-013)
- [x] Commit and tag `v1`

## Phase 7: Lab (v2)
- [x] Job runner, exclusive-GPU step, GPU memory cap
- [x] Fine-tune pipeline (LoRA with Unsloth; 16-bit by Unsloth's advice, DECISIONS D-021) and smoke test
- [x] Heretic pipeline and smoke test
- [x] Lab UI
- [x] Done when: `scripts/accept.sh all` exits 0 (19 of 19 on 2026-12-14)

## Phase 8: wrap up
- [x] `README.md`
- [x] `docs/ARCHITECTURE.md`
- [x] `docs/FINAL_REPORT.md`

## Added by the owner during the build
- [x] Rename to Saraswati, themed around the goddess (DECISIONS D-011)
- [x] Remove every reference to a previous setup that no longer exists
- [x] `scripts/release.ps1`: build, install, shortcuts, git push
- [x] Hugging Face integration: search, files, verified download, optional token (DECISIONS D-014)
- [x] Hugging Face section in the UI
- [x] Web UI reachable from a phone on the same Wi-Fi: switch, QR link, phone layout (DECISIONS D-015)
- [x] Firewall rule for phone access added (`scripts\admin-lan.ps1`, run elevated on 2026-12-14); the server answers on the network address
- [ ] Phone access looked at on the real phone (the owner)
- [x] `apps` tool set: list installed applications, start one with at most one address or document (DECISIONS D-016)
- [x] The Studio: pictures and short clips made on this PC (stable-diffusion.cpp `sd-server`), five models downloaded, acceptance check 20 (DECISIONS D-026)
- [x] Large or slow models are allowed when the UI says so: a warning on the model, and on a slow size (DECISIONS D-026, D-027)
- [x] Qwen4-35B-A3B as the strongest chat model that runs here, with its warning (DECISIONS D-027)
- [x] ComfyUI installed beside the Studio: started and stopped by Saraswati, shares model files, hands the GPU back, acceptance check 21 (DECISIONS D-028)
- [x] Large, seldom used model files moved to D: behind file links, each copy checked by SHA-256 (`scripts/move-model-files.ps1`, DECISIONS D-029)
- [x] Stable Diffusion 3.5 Large in the Studio, the newest and best Stable Diffusion there is (DECISIONS D-029)
- [x] Abliterated builds of Gemma 4 12B, Qwen3.5 9B, Qwen3.5 4B and Qwen4 35B installed, benchmarked and used where they measured as good; the publishers' builds kept (DECISIONS D-029)
- [x] Abliterated Qwen3.6 35B: downloaded to D: in pieces, joined, SHA-256 equal to the published one, registered, benchmarked (the first join was stopped when the PC ran low on memory; finished when the owner said to go on)
- [x] Acceptance on this build, in two runs: `scripts/accept.sh all` passed checks 1 to 19 before it was stopped (same reason); `scripts/accept.sh studio comfyui` passed 20 and 21 when the owner said to go on
- [x] Picture models: nothing to abliterate, and no filter is added; said so in the README and D-029
- [x] "How it works" tab: the setup explained in plain words with diagrams and live readings
