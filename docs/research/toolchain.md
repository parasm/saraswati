# Saraswati toolchain research

Fetched 2026-12-13. Target machine: Windows 10 Pro 22H2 x64, Ryzen 7 9700X, 32 GB RAM, RTX 5060 Ti 16 GB (driver 621.01, CUDA 13.5), VS 2022 + Windows SDK 10.0.26100, Rust 1.100.1 stable-msvc, WebView2, git. Nothing was installed or run; every fact below was read from the cited URL on the fetch date.

Conventions used in this document:

- **Verified** facts carry a source URL.
- **Could not verify** marks a fact that the cited pages did not state or a page that did not load.
- **Unverified, from memory** marks a value that did not come from a fetched page.
- **Inferred** marks a conclusion drawn from verified facts but not stated by any source.
- Constraint for all installs: user-level, no admin, and never pipe a download into a shell. Every `irm ... | iex` line quoted from upstream docs is shown only to record what upstream documents; the route chosen is always "download, inspect, then run or unzip".

Contents: 1 Ollama on Windows, 2 Ollama native API, 3 llama.cpp, 4 llmfit, 5 uv, 6 Node.js and frontend tooling, 7 Tauri 2, 8 Rust crates, 9 PyTorch / Unsloth / bitsandbytes, 10 Open items.

---

## 1. Ollama on Windows

### Version

- Current stable: **v0.40.22**. GitHub API reports `published_at` 2026-12-05T16:41:42Z, `created_at` 2026-12-10, `updated_at` 2026-12-11, `prerelease: false`. The published date is earlier than the created date, so treat the release date as "2026-12-05 to 2026-12-11". Previous: v0.40.21 (2026-12-04), v0.40.20 (2026-11-28).
  Source: https://api.github.com/repos/ollama/ollama/releases/latest , https://github.com/ollama/ollama/releases/tag/v0.40.22
- Release cadence is roughly twice a week, so pin a version in any install script.

### Installer route (OllamaSetup.exe)

- "The Ollama install does not require Administrator, and installs in your home directory by default. You'll need at least 4GB of space for the binary install."
- "It installs in your account without requiring Administrator rights."
- Binaries go to `%LOCALAPPDATA%\Programs\Ollama` ("The installer adds this to your user PATH"). Logs and downloaded updates go to `%LOCALAPPDATA%\Ollama` (`app.log`, `server.log`, `upgrade.log`). Models and configuration go to `%HOMEPATH%\.ollama`.
- Custom location: `OllamaSetup.exe /DIR="d:\some\location"`.
- The installer registers a login item (tray app autostart). Disable under Task Manager > Startup apps.
- System requirements: "Windows 10 22H2 or newer, Home or Pro" and "NVIDIA 551.61 or newer Drivers". This machine meets both.
  Source: https://docs.ollama.com/windows , https://docs.ollama.com/faq
- Download URLs:
  - https://github.com/ollama/ollama/releases/download/v0.40.22/OllamaSetup.exe (2,044,830,112 bytes, sha256 `540e14f8a23d49aa0af3fdcd558e920834482b0c8dfcb8d61ae6356a923dd988`)
  - https://ollama.com/download/OllamaSetup.exe (unversioned; `?version=<v>` selects a version according to install.ps1)
  - Checksums: https://github.com/ollama/ollama/releases/download/v0.40.22/sha256sum.txt
- The official `install.ps1` (https://github.com/ollama/ollama/releases/download/v0.40.22/install.ps1) only downloads `OllamaSetup.exe` to `%TEMP%` and runs it with `/VERYSILENT /NORESTART /SUPPRESSMSGBOXES` (plus `/DIR=` when `OLLAMA_INSTALL_DIR` is set). It adds nothing over running the exe directly.

### Standalone zip route

- "a standalone `ollama-windows-amd64.zip` zip file is available containing only the Ollama CLI and GPU library dependencies for Nvidia. Depending on your hardware, you may also need to download and extract additional packages into the same directory: **AMD GPU**: `ollama-windows-amd64-rocm.zip`, **MLX (CUDA)**: `ollama-windows-amd64-mlx.zip`. This allows for embedding Ollama in existing applications, or running it as a system service via `ollama serve` with tools such as NSSM." and "If you are upgrading from a prior version, you should remove the old directories first."
  Source: https://docs.ollama.com/windows
- v0.40.22 assets:
  - https://github.com/ollama/ollama/releases/download/v0.40.22/ollama-windows-amd64.zip (1,770,695,005 bytes, sha256 `8c07d3b7cdc20d8d5a5e129b44f2001e1bd55a06623c448ddcfa91673103f0a8`)
  - `ollama-windows-amd64-mlx.zip` (927,071,906 bytes, sha256 `cdfd0c21e0d833d578f8ddc744ed1cc3191bff29cdc9cbbec24d29577e391a76`)
  - `ollama-windows-amd64-rocm.zip` (282,148,504 bytes; AMD only, not needed here)
- There is **no separate CUDA zip** any more. The main zip carries NVIDIA libraries. Zip central-directory listing (read by HTTP range request, file not downloaded in full) shows: `ollama.exe`, `lib/ollama/cuda_v12/*` (cublas64_12, cudart64_12, ggml-cuda), `lib/ollama/cuda_v13/*` (cublas64_13, cudart64_13, nvrtc64_130_0, ggml-cuda), `lib/ollama/vulkan/*`, `lib/ollama/ggml-cpu-*.dll`, and also `lib/ollama/llama-server.exe` and `lib/ollama/llama-quantize.exe`.
- Running from the zip (inferred from the doc sentence above; the docs give no step list): unzip to a user folder, set the environment variables for the process, run `ollama.exe serve`. No tray app, no auto-update, no login item.
- **Could not verify**: whether the MLX (CUDA) zip is needed for any model Saraswati would run. The release notes describe MLX as the runtime for specific newer models; GGUF models use the llama.cpp runner in the main zip.

### Environment variables and defaults

Defaults read from `envconfig/config.go` at tag v0.40.22 and from the FAQ.

| Variable | Default | Notes |
|---|---|---|
| `OLLAMA_HOST` | `127.0.0.1:11434` | scheme `http`. "Ollama binds 127.0.0.1 port 11434 by default." |
| `OLLAMA_MODELS` | `%USERPROFILE%\.ollama\models` | "The path to the models directory" |
| `OLLAMA_CONTEXT_LENGTH` | `0` (unset) = VRAM-based rule below | "Context length to use unless otherwise specified (default: 4k/32k/256k based on VRAM)" |
| `OLLAMA_KV_CACHE_TYPE` | `f16` | Options `f16`, `q8_0`, `q4_0`. Global, applies to all models. Only effective when Flash Attention is on. |
| `OLLAMA_FLASH_ATTENTION` | unset = automatic | "Ollama uses Flash Attention automatically when the selected backend and devices support it." `1` forces on, `0` disables. |
| `OLLAMA_MAX_LOADED_MODELS` | `0` (unset) = auto | "The default is 3 * the number of GPUs or 3 for CPU inference." |
| `OLLAMA_KEEP_ALIVE` | `5m` | Duration string or seconds; negative = forever; `0` = unload immediately. |
| `OLLAMA_NUM_PARALLEL` | `0` (unset) = backend default | "other backends default to 1" (non-MLX). Parallel requests multiply context memory. |
| `OLLAMA_MAX_QUEUE` | `512` | 503 when full. |
| `OLLAMA_LOAD_TIMEOUT` | `5m` | |
| `OLLAMA_ORIGINS` | localhost, 127.0.0.1, 0.0.0.0 (any port, http/https) plus `app://*`, `file://*`, `tauri://*`, `vscode-webview://*`, `vscode-file://*` | `tauri://*` is allowed by default. |
| `OLLAMA_NO_CLOUD` | off | `1` disables cloud models and web search. Also `disable_ollama_cloud` in `~/.ollama/server.json`. |
| `OLLAMA_GPU_OVERHEAD` | `0` | bytes reserved per GPU |
| `OLLAMA_DEBUG` | INFO | `1` = DEBUG, `2` = TRACE |

Sources: https://raw.githubusercontent.com/ollama/ollama/v0.40.22/envconfig/config.go , https://docs.ollama.com/faq

On Windows "Ollama inherits your user and system environment variables"; set them per user and restart the tray app. For a child process spawned by Saraswati, set them in the child's environment instead.

### Default context length rule

> Ollama defaults to the following context lengths based on VRAM:
> - < 24 GiB VRAM: 4k context
> - 24-48 GiB VRAM: 32k context
> - >= 48 GiB VRAM: 256k context

"Tasks which require large context like web search, agents, and coding tools should be set to at least 64000 tokens."
Source: https://docs.ollama.com/context-length

The FAQ separately says "By default, Ollama uses a context window size of 4096 tokens." Both agree for this machine: **a 16 GB card gets a 4k default context.** Saraswati must set context explicitly (`OLLAMA_CONTEXT_LENGTH` or per-request `options.num_ctx`). `ollama ps` shows the allocated context and the CPU/GPU split.

### RTX 50-series

- Supported out of the box. The hardware table lists compute capability 12.0 "GeForce RTX 50xx: `RTX 5060` `RTX 5060 Ti` `RTX 5070` `RTX 5070 Ti` `RTX 5080` `RTX 5090`". "Ollama supports Nvidia GPUs with compute capability 5.0+ and driver version 550 and newer."
  Source: https://docs.ollama.com/gpu
- The zip bundles both `cuda_v12` and `cuda_v13` runtimes, so no CUDA Toolkit install is needed.

---

## 2. Ollama native API (for writing the client)

Base URL `http://localhost:11434/api`. Streaming endpoints return `application/x-ndjson` (one JSON object per line); `"stream": false` returns one `application/json` object. "Ollama's API isn't strictly versioned, but the API is expected to be stable and backwards compatible."
Sources: https://docs.ollama.com/api/introduction , https://docs.ollama.com/api/streaming

### POST /api/chat

Request fields (`ChatRequest`): `model` (required), `messages` (required), `tools`, `format` (`"json"` or a JSON schema object), `options` (`ModelOptions`: `seed`, `temperature`, `top_k`, `top_p`, `min_p`, `stop`, `num_ctx`, `num_predict`, additional properties allowed), `stream` (default `true`), `think`, `keep_alive` (string or number; "`5m` or `0` to unload immediately"), `logprobs`, `top_logprobs`.

Message (`ChatMessage`): `role` (`system` | `user` | `assistant` | `tool`), `content`, `images` (base64 strings), `tool_calls`.

Stream chunk (`ChatStreamEvent`): `model`, `created_at`, `message` {`role`, `content` (partial text), `thinking` (partial thinking text), `tool_calls`, `images`}, `done`, and on the final chunk `done_reason` (e.g. `stop`, `length`), `total_duration`, `load_duration`, `prompt_eval_count`, `prompt_eval_duration`, `eval_count`, `eval_duration` (durations in nanoseconds). The non-streaming response also documents `prompt_eval_cached_count`.
Source: https://docs.ollama.com/api/chat

Tool definition:

```json
{
  "type": "function",
  "function": {
    "name": "get_temperature",
    "description": "Get the current temperature for a city",
    "parameters": {
      "type": "object",
      "required": ["city"],
      "properties": {
        "city": {"type": "string", "description": "The name of the city"}
      }
    }
  }
}
```

Tool call shape and sending results back (verbatim from the tool-calling page):

```shell
curl -s http://localhost:11434/api/chat -H "Content-Type: application/json" -d '{
  "model": "qwen3",
  "messages": [
    {"role": "user", "content": "What is the temperature in New York?"},
    {
      "role": "assistant",
      "tool_calls": [
        {
          "type": "function",
          "function": {
            "index": 0,
            "name": "get_temperature",
            "arguments": {"city": "New York"}
          }
        }
      ]
    },
    {"role": "tool", "tool_name": "get_temperature", "content": "22°C"}
  ],
  "stream": false
}'
```

Key points:

- `function.arguments` is a **JSON object**, not a JSON-encoded string (differs from the OpenAI format).
- `function.index` orders parallel calls.
- Tool results are messages with `role: "tool"`, `tool_name`, and string `content`, one per call, in call order.
- The Go type at v0.40.22 also has an optional `id` on `ToolCall` and optional `tool_call_id` on `Message` (`api/types.go`). The docs pages do not mention either. **Could not verify** from docs when the server populates `id`; treat it as optional and match results by `tool_name` plus order.
- Streaming: "When streaming, gather every chunk of `thinking`, `content`, and `tool_calls`, then return those fields together with any tool results in the follow-up request." The official examples append each chunk's `tool_calls` entries to a list (`tool_calls.extend(chunk.message.tool_calls)`) and then use each entry as a complete call. The OpenAPI schema describes the field as "Partial tool calls, if any". **Could not verify** an explicit statement that a single call's arguments are never split across chunks; the examples assume each entry is complete.
- The assistant message sent back must include the accumulated `thinking`, `content`, and `tool_calls`.

Streaming accumulation loop (verbatim, Python SDK, from the tool-calling page):

```python
  thinking = ''
  content = ''
  tool_calls = []

  done_thinking = False
  # accumulate the partial fields
  for chunk in stream:
    if chunk.message.thinking:
      thinking += chunk.message.thinking
      print(chunk.message.thinking, end='', flush=True)
    if chunk.message.content:
      if not done_thinking:
        done_thinking = True
        print('\n')
      content += chunk.message.content
      print(chunk.message.content, end='', flush=True)
    if chunk.message.tool_calls:
      tool_calls.extend(chunk.message.tool_calls)
      print(chunk.message.tool_calls)

  # append accumulated fields to the messages
  if thinking or content or tool_calls:
    messages.append({'role': 'assistant', 'thinking': thinking, 'content': content, 'tool_calls': tool_calls})

  if not tool_calls:
    break

  for call in tool_calls:
    if call.function.name == 'get_temperature':
      result = get_temperature(**call.function.arguments)
    else:
      result = 'Unknown tool'
    messages.append({'role': 'tool', 'tool_name': call.function.name, 'content': result})
```

Sources: https://docs.ollama.com/capabilities/tool-calling , https://docs.ollama.com/capabilities/streaming , https://raw.githubusercontent.com/ollama/ollama/v0.40.22/api/types.go

### Thinking

- Request field `think`: `true` (request thinking), `false` (no thinking; "Models that cannot disable thinking use their lowest supported level instead"), `null` (model default), or a string level taken exactly from `/api/show`. "Numbers are not supported."
- Output: chat returns `message.thinking` and `message.content` as separate fields; generate returns `thinking` and `response`. In a stream, thinking chunks arrive before content chunks.
- Discover controls with `/api/show`; the response has a top-level `thinking` object:

```json
{
  "thinking": {
    "values": ["low", "medium", "high"],
    "default": "medium"
  }
}
```

- "`values: [false]` means the model does not support thinking." If `thinking` is omitted the model has no thinking metadata.
  Source: https://docs.ollama.com/capabilities/thinking

### Vision

- Images go in the message as `images: ["<base64>"]`. Source: https://docs.ollama.com/api/chat (Images example).

### Errors

- Error body: `{"error": "..."}` with an HTTP status. Mid-stream errors arrive as an NDJSON line `{"error":"..."}` with the status unchanged.
- "For `/api/chat` and `/api/generate`, a stream that ends without `done: true` is incomplete, even with HTTP `200`."
- Local server returns `503` when the queue is full and the nonstandard `499` when a request is cancelled before generation begins.
  Source: https://docs.ollama.com/api/errors

### GET /api/tags

Response `{ "models": [ ... ] }`, each: `name`, `model`, `modified_at`, `size` (bytes on disk), `digest`, `details` {`format`, `family`, `families`, `parameter_size`, `quantization_level`}, plus `remote_model` / `remote_host` for cloud models.
Source: https://docs.ollama.com/api/tags

### GET /api/ps

Response `{ "models": [ ... ] }`, each: `name`, `model`, `size` (total bytes), `digest`, `details`, `expires_at`, `size_vram` (bytes in VRAM), `context_length` (allocated context). The Go struct also has an optional `runner` string.

- GPU vs CPU split: `size_vram / size`. Equal means 100% GPU; `size_vram` of 0 means 100% CPU. (The docs give the two fields; the ratio rule is inferred and matches the `PROCESSOR` column described in the FAQ.)
  Sources: https://docs.ollama.com/api/ps , https://raw.githubusercontent.com/ollama/ollama/v0.40.22/api/types.go

### POST /api/pull

Request: `model` (required), `insecure`, `stream` (default true). Stream events: `status`, and during downloads `digest`, `total`, `completed` (bytes).

Sequence (from the repo API doc): `{"status":"pulling manifest"}`, then repeated `{"status":"pulling <digest>","digest":"...","total":2142590208,"completed":241970}` ("Until any of the download is completed, the `completed` key may not be included"), then `verifying sha256 digest`, `writing manifest`, `removing any unused layers`, `success`. "Cancelled pulls are resumed from where they left off, and multiple calls will share the same download progress."
Sources: https://docs.ollama.com/api/pull , https://raw.githubusercontent.com/ollama/ollama/v0.40.22/docs/api.md

### POST /api/create (importing a GGUF)

The request is JSON fields, **not Modelfile text**. `CreateRequest`: `model` (required), `from` (existing model name), `files` (map of file name to `sha256:<digest>`), `template`, `renderer`, `parser`, `system`, `parameters` (object), `messages`, `license`, `quantize`, `requires`, `capabilities`, `draft_files`, `draft_quantize`, `stream` (default true).

GGUF import is two steps:

1. Push the file as a blob: `POST /api/blobs/sha256:<digest>` with the file as the body. Returns 201 Created, or 400 if the digest does not match. `HEAD /api/blobs/sha256:<digest>` returns 200 if it already exists, 404 if not.

```shell
curl -T model.gguf -X POST http://localhost:11434/api/blobs/sha256:29fdb92e57cf0827ded04ae6461b5931d01fa595843f55d36f5b275a52087dd2
```

2. Create the model referencing the blob:

```shell
curl http://localhost:11434/api/create -d '{
  "model": "my-gguf-model",
  "files": {
    "model.gguf": "sha256:432f310a77f4650a88d0fd59ecdd7cebed8d684bafea53cbff0473542964f0c3"
  }
}'
```

Stream statuses: `parsing GGUF`, `using existing layer sha256:...`, `writing manifest`, `success`. "For a split GGUF model, include each shard under its original split filename."

- "Ollama does not quantize GGUF models during import. Prepare and quantize them first with a GGUF tool such as llama.cpp's `llama-quantize`."
- The blob endpoints are documented in the repo `docs/api.md` and present in `server/routes.go` at v0.40.22, but are **not on docs.ollama.com**.
- The CLI alternative still uses a Modelfile: `FROM /path/to/file.gguf` then `ollama create my-model`.
  Sources: https://docs.ollama.com/api/create , https://docs.ollama.com/import , https://raw.githubusercontent.com/ollama/ollama/v0.40.22/docs/api.md , https://raw.githubusercontent.com/ollama/ollama/v0.40.22/server/routes.go

### DELETE /api/delete

`curl -X DELETE http://localhost:11434/api/delete -d '{"model": "gemma4"}'`. 200 on success. Source: https://docs.ollama.com/api/delete

### POST /api/show

Request: `model`, `verbose`. Response: `parameters` (text), `license` (deprecated) and `licenses`, `modified_at`, `details`, `template`, `renderer`, `parser`, `template_source`, `capabilities` (array of strings), `model_info` (GGUF metadata, includes `<arch>.context_length`), `thinking` {`values`, `default`}.

Capability strings defined at v0.40.22: `completion`, `tools`, `insert`, `vision`, `embedding`, `thinking`, `image`, `audio`, `decision`, `speech`.
Sources: https://docs.ollama.com/api-reference/show-model-details , https://raw.githubusercontent.com/ollama/ollama/v0.40.22/types/model/capability.go

Note: the URL `https://docs.ollama.com/api/show` returns 404; the page lives at `/api-reference/show-model-details`.

### Load, unload, context per request

- Preload: `curl http://localhost:11434/api/chat -d '{"model": "mistral"}'` (empty request).
- Unload now: `curl http://localhost:11434/api/generate -d '{"model": "llama3.2", "keep_alive": 0}'`.
- Keep forever: `"keep_alive": -1`.
- Per-request context: `"options": {"num_ctx": 4096}`. The request `keep_alive` overrides `OLLAMA_KEEP_ALIVE`.
  Source: https://docs.ollama.com/faq

### Other

- `GET /api/version` returns `{"version": "..."}`; `GET /` returns "Ollama is running". Source: routes.go at v0.40.22.
- OpenAI-compatible routes on the same port: `/v1/chat/completions`, `/v1/completions`, `/v1/embeddings`, `/v1/models`, `/v1/responses`; Anthropic-compatible `/v1/messages`.

---

## 3. llama.cpp

### Versioning changed

- The project now uses semantic versions. GitHub "latest" release: **v1.1.1**, published 2026-12-04. That release object has **one asset, `nightly-tag.txt`**, whose content is `b12977`. Binaries are attached to the matching nightly build tag **b12977** (published 2026-12-04, flagged `prerelease: true`).
  Sources: https://api.github.com/repos/ggml-org/llama.cpp/releases/latest , https://github.com/ggml-org/llama.cpp/releases/tag/b12977
- `docs/release.md` on master says "Currently releases are not published to github releases, only nightly/development builds are available there", which is out of step with the v1.1.1 release object. The practical rule: read `nightly-tag.txt` from the `v*` release, then download from that `b*` tag.
  Source: https://raw.githubusercontent.com/ggml-org/llama.cpp/master/docs/release.md

### Windows prebuilt zips (tag b12977)

| Build | Zip | Runtime DLL zip |
|---|---|---|
| CUDA 13 x64 | `llama-b12977-bin-win-cuda-13.5-x64.zip` (234,761,095 bytes) | `cudart-llama-bin-win-cuda-13.5-x64.zip` (426,314,199 bytes) |
| CUDA 12 x64 | `llama-b12977-bin-win-cuda-12.4-x64.zip` (375,547,503 bytes) | `cudart-llama-bin-win-cuda-12.4-x64.zip` (391,443,627 bytes) |
| CPU x64 | `llama-b12977-bin-win-cpu-x64.zip` (25,598,865 bytes) | none |
| Vulkan x64 | `llama-b12977-bin-win-vulkan-x64.zip` (38,599,391 bytes) | none |

Also published: SYCL, OpenVINO 2026.5, ROCm 10.0, and arm64 variants. Base URL: `https://github.com/ggml-org/llama.cpp/releases/download/b12977/<name>`.

Choice for this machine (driver reports CUDA 13.5): 

- https://github.com/ggml-org/llama.cpp/releases/download/b12977/llama-b12977-bin-win-cuda-13.5-x64.zip
- https://github.com/ggml-org/llama.cpp/releases/download/b12977/cudart-llama-bin-win-cuda-13.5-x64.zip

Unzip both into the same user folder. No CUDA Toolkit install needed.

Contents, read from the zip central directory by HTTP range request:

- Main CUDA 13.5 zip: `llama-server.exe`, `llama-quantize.exe`, `llama-cli.exe`, `llama.exe` (new unified front end), `llama-bench.exe`, `llama-completion.exe`, `llama-gguf-split.exe`, `llama-imatrix.exe`, `llama-mtmd-cli.exe`, `llama-perplexity.exe`, `llama-tokenize.exe`, `llama-tts.exe`, `llama-fit-params.exe`, `ggml-rpc-server.exe`, plus `llama.dll`, `ggml*.dll`, `ggml-cuda.dll`, `mtmd.dll`, `libomp.dll`. **Both `llama-server.exe` and `llama-quantize.exe` are included.** No `.py` files were seen in the listing.
- cudart zip: `cublas64_13.dll`, `cublasLt64_13.dll`, `cudart64_13.dll`.

Other install channels (not chosen):

- `irm https://llama.app/install.ps1 | iex` installs a single `llama.exe` into `%LOCALAPPDATA%\Microsoft\WindowsApps` (user level). The script was read: for NVIDIA it runs a CUDA probe, and if the probe exits 5 it prints "NVIDIA GPU detected, but the CUDA Toolkit is not installed" and falls back to Vulkan or CPU. So that route **needs the CUDA Toolkit installed**; the GitHub zip plus cudart zip does not.
  Source: https://llama.app/install.ps1 (fetched and read, not run)
- `winget install llama.cpp`, conda-forge. Source: https://raw.githubusercontent.com/ggml-org/llama.cpp/master/docs/install.md
- The README now shows `llama cli -hf <repo>` and `llama serve -hf <repo>` as the quick start. The server README still documents `llama-server`.

### convert_hf_to_gguf.py

- Lives at the repository root: https://github.com/ggml-org/llama.cpp/blob/master/convert_hf_to_gguf.py . It is not in the Windows zips.
- The root script is now small (about 15 KB) and `pyproject.toml` packages a `conversion` directory alongside it, so the script needs a **source checkout** (git clone or source archive of the matching tag), not just the single file.
- `pyproject.toml`: `requires-python = '>=3.10,<3.16'`; dependencies `numpy (>=2.2.6,<3.0.0)` for Python < 3.14, `sentencepiece (>=0.1.98,<0.3.0)`, `transformers (==4.57.6)`, `protobuf (>=4.21.0,<5.0.0)`, `torch (>=2.6.0,<3.0.0)`, `gguf @ ./gguf-py`.
- `requirements/requirements-convert_hf_to_gguf.txt`: includes `requirements-convert_legacy_llama.txt` (`numpy~=2.2.6` for Python < 3.14, `sentencepiece>=0.1.98,<0.3.0`, `transformers==4.57.6`, `gguf>=0.1.0`, `protobuf>=4.21.0,<5.0.0`), adds `--extra-index-url https://download.pytorch.org/whl/cpu` and `torch==2.11.0; python_version < "3.15"`.
- Install commands from the quantize README:

```bash
python3 -m pip install -r requirements.txt
```

```bash
uv pip install -r requirements.txt --index-strategy unsafe-best-match
```

- Convert, then quantize:

```
python convert_hf_to_gguf.py --outfile gemma-4-E2B-it-bf16.gguf --outtype bf16 --remote google/gemma-4-E2B-it
```

```bash
./build/bin/llama-quantize gemma-4-E2B-it-bf16.gguf gemma-4-E2B-it-Q4_K_M.gguf Q4_K_M
```

- "For compatibility reasons, the Python requirements install transformers 4, but more and more models (like Gemma 4) require transformers 5. You can safely `pip install -U transformers` to get the latest version."
- The converter pins `torch==2.11.0` (CPU). That conflicts with the fine-tuning environment in section 9, so use a **separate venv** for conversion.
  Sources: https://raw.githubusercontent.com/ggml-org/llama.cpp/master/pyproject.toml , https://raw.githubusercontent.com/ggml-org/llama.cpp/master/requirements/requirements-convert_hf_to_gguf.txt , https://raw.githubusercontent.com/ggml-org/llama.cpp/master/tools/quantize/README.md

### llama-server basics

- Default listen address: "by default listens on `127.0.0.1:9931`" and `--port PORT` "(default: 9931)". This differs from the 8080 default of earlier releases, and the Docker examples in the same README still show 8080. Always pass `--host` and `--port` explicitly.
- `-c, --ctx-size N` default 0 = loaded from model. `-ngl` default `auto`. `-np, --parallel` default -1 = auto. `--api-key KEY`. `-a, --alias`.
- `--ui / --no-ui` (alias `--webui / --no-webui`): the built-in chat app ("Llama Chat") is enabled by default.
- `--sleep-idle-seconds SECONDS` (default -1 = disabled).
  Source: https://raw.githubusercontent.com/ggml-org/llama.cpp/master/tools/server/README.md

### Router mode (multi-model)

"To start in router mode, launch `llama-server` **without specifying any model**".

Flags:

- `--models-dir PATH`: "directory containing models for the router server (default: disabled)"
- `--models-preset PATH`: "path to INI file containing model presets for the router server (default: disabled)"
- `--models-max N`: "maximum number of models to load simultaneously (default: 4, 0 = unlimited)"
- `--models-memory-margin N`: "MiB of device memory to keep free per device, unload LRU models until a new one fits (default: 0, 0 = disabled)"
- `--models-autoload / --no-models-autoload`: default enabled
- Model sources: the cache (`LLAMA_CACHE`), `--models-dir`, `--models-preset`. Multi-file models (mmproj or shards) go in a subdirectory; the projector file name must start with `mmproj`.

Preset file example (verbatim):

```ini
version = 1

; (Optional) This section provides global settings shared across all presets.
; If the same key is defined in a specific preset, it will override the value in this global section.
[*]
c = 8192
n-gpu-layers = 8

; If the key corresponds to an existing model on the server,
; this will be used as the default config for that model
[ggml-org/MY-MODEL-GGUF:Q8_0]
; string value
chat-template = chatml
; numeric value
n-gpu-layers = 123
; flag value (for certain flags, you need to use the "no-" prefix for negation)
jinja = true
; shorthand argument (for example, context size)
c = 4096
; environment variable name
LLAMA_ARG_CACHE_RAM = 0
; file paths are relative to server's CWD
model-draft = ./my-models/draft.gguf
; but it's RECOMMENDED to use absolute path
model-draft = /Users/abc/my-models/draft.gguf

; If the key does NOT correspond to an existing model,
; you need to specify at least the model path or HF repo
[custom_model]
model = /Users/abc/my-awesome-model-Q4_K_M.gguf
```

Preset-only options: `load-on-startup`, `stop-timeout` (default 10 s), `dedup-cache-models`.

Routing: POST endpoints route on the `"model"` field in the JSON body; GET endpoints use `?model=<url-encoded id>`. Autoload can be controlled per request with `?autoload=true|false`.

Router endpoints: `GET /models` (list with status and a `memory` object), `POST /models/load` (`{"model": "..."}`), `POST /models/unload` (add `?wait=1` to return after the process exits), `GET /models/sse` (events), `POST /models` (download), `DELETE /models`.

With `--fit` on (the default) an instance "takes the largest context that fits at load time". Pin context with `-c` in a preset to leave room for other models.
Source: https://raw.githubusercontent.com/ggml-org/llama.cpp/master/tools/server/README.md (section "Using multiple models")

### OpenAI-compatible endpoints and tool calling

- `GET /v1/models`, `POST /v1/completions`, `POST /v1/chat/completions`, `POST /v1/responses`, `POST /v1/embeddings`, `POST /v1/audio/speech`, token counting at `/v1/chat/completions/input_tokens` and `/v1/responses/input_tokens`. Anthropic-compatible `POST /v1/messages`. Native: `/health`, `/completion`, `/tokenize`, `/detokenize`, `/apply-template`, `/embedding`, `/reranking`, `/infill`, `/props`, `/slots`, `/metrics`, `/lora-adapters`.
- Tool calling: "OpenAI-style function calling is supported with the `--jinja` flag (and may require a `--chat-template-file` override to get the right tool-use compatible Jinja template; worst case, `--chat-template chatml` may also work)."
- The flag table says `--jinja, --no-jinja`: "whether to use jinja template engine for chat (default: enabled)". So tool calling is on by default; pass `--jinja` anyway for clarity.
- "Multiple/parallel tool calling is supported on some models but disabled by default, enable it by passing `"parallel_tool_calls": true` in the completion endpoint payload."
- Unrecognized templates fall back to a generic tool-call handler (log line `Chat format: Generic`).
- Reasoning: returned in `reasoning_content`; flags `--reasoning-format`, `-rea, --reasoning [on|off|auto]`, `--reasoning-effort`, `--reasoning-budget N`.
- Responses include a `timings` object (`cache_n`, `prompt_n`, `prompt_ms`, ...).
- Experimental built-in agent features exist (`--tools`, `--mcp-servers-config PATH`). Not needed for Saraswati; both restrict CORS to localhost when enabled.
  Sources: https://raw.githubusercontent.com/ggml-org/llama.cpp/master/tools/server/README.md , https://raw.githubusercontent.com/ggml-org/llama.cpp/master/docs/function-calling.md

---

## 4. llmfit

- Current version: **v1.1.24**, published **2026-12-13T13:11:33Z** (the day of this research, hours old). Previous v1.1.23. The crate has 124 published versions since 2026-02-15, so it moves fast.
  Sources: https://api.github.com/repos/AlexsJones/llmfit/releases/latest , https://crates.io/api/v1/crates/llmfit
- No-admin Windows route, prebuilt binary:
  - https://github.com/AlexsJones/llmfit/releases/download/v1.1.24/llmfit-v1.1.24-x86_64-pc-windows-msvc.zip (7,691,794 bytes)
  - https://github.com/AlexsJones/llmfit/releases/download/v1.1.24/llmfit-v1.1.24-x86_64-pc-windows-msvc.zip.sha256
- Windows binaries are Authenticode-signed via SignPath; "Windows binaries are only published once that release's `sign-windows` job has signed, repackaged, and re-checksummed them".
- Other documented routes: `winget install --exact --id AlexsJones.llmfit`, `scoop install llmfit`, and "You can also install llmfit as a Python package in the normal way with tools such as pip or uv" (PyPI `llmfit` 1.1.24 has a `win_amd64` wheel).
- `cargo install llmfit`: the crate exists on crates.io at 1.1.24, but the README does not document a cargo install. **Could not verify** that it is a supported route.
  Source: https://raw.githubusercontent.com/AlexsJones/llmfit/main/README.md

### JSON subcommands (current)

```sh
llmfit --json system     # Hardware specs as JSON
llmfit --json fit -n 10  # Top 10 fits as JSON
llmfit recommend --json  # Top 5 recommendations (JSON is default for recommend)
llmfit plan "Qwen/Qwen2.5-Coder-0.5B-Instruct" --context 8192 --json
```

- "Add `--json` to any subcommand for machine-readable output". For `system` and `fit` the docs put `--json` before the subcommand.
- `llmfit recommend`: "JSON is the default, and this subcommand has no switch that turns it off." `--json` takes no value. Options: `--limit N` (default 5), `--use-case <general|coding|reasoning|chat|multimodal|embedding>`, `--min-fit`, `--runtime`, `--force-runtime`, `--capability`, `--csv`, `--output-llamacpp`.
- Add `--codes` to get machine codes (`good`, `gpu`) instead of display strings (`Good`, `GPU`) in `fit_level`, `run_mode`, `runtime`, `capabilities`. "The display strings are deprecated: the next major release prints the codes by default." Use `--codes` from day one.
- Hardware overrides: `--memory=24G`, `--ram=64G`, `--cpu-cores`, `--memory-percent=90`, `--max-context 16384`, `--profile <name|file>`.
- Output document: `{ "system": {...}, "models": [...] }`, pretty-printed, one document on stdout. Exit codes: 0 success, 1 failure, 2 clap usage error. There is no schema version field; "Record the `llmfit --version` string next to anything you persist."
- `system` keys: `total_ram_gb`, `available_ram_gb`, `cpu_cores`, `cpu_name`, `has_gpu`, `gpu_vram_gb`, `gpu_available_gb`, `gpu_name`, `gpu_count`, `unified_memory`, `backend` (`CUDA`, `Metal`, `ROCm`, `Vulkan`, `SYCL`, `CPU (ARM)`, `CPU (x86)`, `NPU (Ascend)`), `gpus[]` (`name`, `vram_gb`, `backend`, `count`, `unified_memory`, `free_vram_gb`, `memory_bandwidth_gbps`, `pcie_links`).
- `models[]` keys include: `name`, `provider`, `params_b`, `context_length`, `usable_context`, `fit_level`, `run_mode`, `score`, `score_components`, `estimated_tps`, `runtime`, `best_quant`, `format`, `memory_required_gb`, `memory_available_gb`, `utilization_pct`, `gguf_sources[]` (`repo`, `provider`), `capability_ids` (`vision`, `tool_use`, `audio`, `tts`), `license`.
- Also available: `llmfit serve --host 0.0.0.0 --port 8787` with REST endpoints `/health`, `/api/v1/system`, `/api/v1/models`; `llmfit doctor`; `llmfit info "<model>"`; `llmfit bench`.
  Sources: https://raw.githubusercontent.com/AlexsJones/llmfit/main/docs/cli.md , https://raw.githubusercontent.com/AlexsJones/llmfit/main/docs/json-output.md

### Windows notes

- "**Windows** -- RAM and CPU detection works. NVIDIA GPU detection via `nvidia-smi` if installed." It shells out to `nvidia-smi`, which is present on this machine.
- `gpus[].free_vram_gb` is "`null` when the backend does not report it (Metal, Intel, **Windows**, name-only fallbacks, unified memory)". Saraswati must get free VRAM itself (NVML, section 8).
  Source: https://raw.githubusercontent.com/AlexsJones/llmfit/main/docs/platform-support.md

---

## 5. uv

- Current version: **0.13.15**, released 2026-12-12.
  Source: https://api.github.com/repos/astral-sh/uv/releases/latest
- Direct zip (chosen route; unpack `uv.exe`, `uvx.exe`, `uvw.exe` into a user folder on PATH):
  - https://github.com/astral-sh/uv/releases/download/0.13.15/uv-x86_64-pc-windows-msvc.zip (16,060,919 bytes)
  - https://github.com/astral-sh/uv/releases/download/0.13.15/uv-x86_64-pc-windows-msvc.zip.sha256
  - The release notes also list a mirror host: `https://releases.astral.sh/github/uv/releases/download/0.13.15/...`
- Standalone installer script (download and read before running):
  - https://astral.sh/uv/install.ps1 (latest) or https://astral.sh/uv/0.13.15/install.ps1 (pinned)
  - Same file as a release asset: https://github.com/astral-sh/uv/releases/download/0.13.15/uv-installer.ps1 (23,293 bytes)
  - Documented invocation: `powershell -ExecutionPolicy ByPass -c "irm https://astral.sh/uv/install.ps1 | iex"` (do not use the piped form; download and inspect first).
  - Installs to `%USERPROFILE%\.local\bin` (`uv.exe`, `uvx.exe`, `uvw.exe`). `UV_INSTALL_DIR` changes the location. `UV_NO_MODIFY_PATH=1` stops PATH edits. `UV_UNMANAGED_INSTALL=<path>` installs to a path and disables self-update.
- Self-update (`uv self update`) works only for standalone-installer installs. A manually unzipped binary is updated by replacing the files.
  Sources: https://raw.githubusercontent.com/astral-sh/uv/main/docs/getting-started/installation.md , https://raw.githubusercontent.com/astral-sh/uv/main/docs/reference/installer.md

### Managed Python

- `uv python install` installs the latest Python; `uv python install 3.12` a specific one; `uv python list` shows available and installed.
- "uv uses distributions from the Astral `python-build-standalone` project." No admin, no registry installer.
- "By default, uv will automatically download Python versions when they are required." For example `uv venv` installs Python if none exists.
- "uv only installs a _versioned_ executable by default" (e.g. `python3.12`). `uv python install --default` (experimental) adds `python` and `python3`.
- Storage on Windows: cache `%LOCALAPPDATA%\uv\cache`; persistent data `%APPDATA%\uv\data` (managed Pythons under `python`, tools under `tools`); executables `%USERPROFILE%\.local\bin`. Overrides: `UV_PYTHON_INSTALL_DIR`, `UV_TOOL_DIR`, `UV_CACHE_DIR`.
- Release 0.13.15 adds CPython 3.14.11 and 3.15.3.
- **Could not verify**: how uv treats the Microsoft Store `python.exe` stub that is on this machine. Use `uv python install <version>` and pass `--python <version>` explicitly so discovery never lands on the stub; `--managed-python` / `--no-managed-python` flags exist per the docs.
  Sources: https://raw.githubusercontent.com/astral-sh/uv/main/docs/guides/install-python.md , https://raw.githubusercontent.com/astral-sh/uv/main/docs/reference/storage.md

---

## 6. Node.js and frontend tooling

### Node.js

- Current LTS: **v26.15.0** "Lithium", dated 2026-12-07, bundles npm 11.21.3. The newest entry in the dist index is v27.0.0-alpha (not for use).
  Source: https://nodejs.org/dist/index.json
- Portable zip (chosen route, no MSI, no admin): https://nodejs.org/dist/v26.15.0/node-v26.15.0-win-x64.zip (41,178,511 bytes, HTTP 200 confirmed)
  - sha256 `879421a4c4fc4c77a55c8e12ac1e1dadb3c4d4a52292d89d86a853468ba97f53`
  - Checksums: https://nodejs.org/dist/v26.15.0/SHASUMS256.txt
  - Unzip to a user folder and add that folder to the user PATH (`node.exe`, `npm.cmd`, `npx.cmd` sit at the top level; inferred from the standard zip layout, not checked by listing this zip).
- Version managers, for comparison:
  - fnm v1.39.0 (2026-03-06), asset `fnm-windows.zip`. Source: https://api.github.com/repos/Schniz/fnm/releases/latest
  - Volta v2.0.2 (2024-12-05), two years without a release. Source: https://api.github.com/repos/volta-cli/volta/releases/latest
  - Neither is clearly better for a single pinned LTS. The portable zip has fewer moving parts (no shell hook). Choose fnm only if multiple Node versions are needed.

### npm packages (registry `latest` tags, 2026-12-13)

| Package | Version | Published | Notes |
|---|---|---|---|
| vite | 8.4.2 | 2026-12-08 | engines `node ^20.19.0 || >=22.12.0` |
| @vitejs/plugin-react | 6.3.1 | 2026-12-02 | same engines |
| react / react-dom | 19.3.1 | 2026-10-14 | |
| typescript | 7.0.2 | 2026-07-08 | `rc` tag is 7.1.1-rc; engines `node >=16.20.0` |
| @playwright/test / playwright | 1.66.0 | 2026-12-10 | engines `node >=20` |
| @tauri-apps/cli | 2.13.1 | 2026-12-12 | `next` tag is 3.0.0-alpha.7 |
| @tauri-apps/api | 2.13.0 | 2026-11-28 | |
| ollama (JS SDK) | 0.6.4 | 2026-09-29 | optional; Saraswati's client is Rust |

Source: https://registry.npmjs.org/<package> for each.

- TypeScript is on a new major (7.x). **Could not verify** from the registry what changed versus 5.x/6.x; (unverified, from memory: 7.x is the native-compiler line with changed tooling/API surface). Check any tool that embeds the TypeScript API (ESLint plugins, ts-node style runners) before assuming it works with 7.x. Scaffold with the Vite template and keep whatever TypeScript range it pins.

### Playwright

- Install browsers with the Playwright CLI: `npx playwright install` (all default browsers) or `npx playwright install chromium`.
- "Playwright downloads Chromium, WebKit and Firefox browsers into the OS-specific cache folders: `%USERPROFILE%\AppData\Local\ms-playwright` on Windows". User-level, no admin.
- "Playwright ships a regular Chromium build for headed operations and a separate chromium headless shell for headless mode." For headless-only use: `npx playwright install --only-shell` (the docs show it as `npx playwright install --with-deps --only-shell`; `--with-deps` / `install-deps` install OS packages and are shown with `sudo` for Linux).
- Opting into new headless mode uses `channel: 'chromium'`; then `--no-shell` skips the headless shell download.
- Playwright can also drive installed browsers via `channel: 'msedge'` or `'chrome'` without downloading Chromium. Edge is present on Windows 10, so this is a fallback if the download is blocked.
- Proxy and mirror variables shown on the page: `HTTPS_PROXY`, `PLAYWRIGHT_DOWNLOAD_HOST`, `PLAYWRIGHT_DOWNLOAD_CONNECTION_TIMEOUT`.
- Playwright tests the web UI in Chromium, not inside the Tauri WebView2 window. That matches the Saraswati design (UI served over http://127.0.0.1 by the Rust server).
  Source: https://raw.githubusercontent.com/microsoft/playwright/main/docs/src/browsers.md

---

## 7. Tauri 2

### Versions (2026-12-13)

| Package | Version | Date | Notes |
|---|---|---|---|
| tauri (crate) | 2.13.1 | 2026-12-12 | MSRV 1.92, edition 2024 |
| tauri-build | 2.8.1 | 2026-12-12 | |
| tauri-cli (cargo) | 2.13.1 | 2026-12-12 | |
| @tauri-apps/cli (npm) | 2.13.1 | 2026-12-12 | |
| @tauri-apps/api (npm) | 2.13.0 | 2026-11-28 | |
| tauri-plugin-shell | 2.6.0 | 2026-10-28 | needed for sidecars |

Tauri 3.0.0-alpha.7 exists (`next`); do not use it. Rust 1.100.1 satisfies MSRV 1.92.
Sources: https://crates.io/api/v1/crates/tauri , https://registry.npmjs.org/@tauri-apps%2Fcli

CLI install options: `npm install -D @tauri-apps/cli` then `npm run tauri dev`, or

```
cargo install tauri-cli --version "^2.0.0" --locked
cargo tauri dev
```

Source: https://v2.tauri.app/start/create-project/ . The npm package ships a prebuilt binary, so it avoids a long cargo build. Both are user-level.

### Windows prerequisites

- "Tauri uses the Microsoft C++ Build Tools for development as well as Microsoft Edge WebView2. These are both required for development on Windows." Both are already present (VS 2022 Community, WebView2 runtime).
- "WebView 2 is already installed on Windows 10 (from version 1803 onward)".
- MSVC Rust toolchain must be the default host (`rustup default stable-msvc`); already the case.
- "Building MSI packages on Windows requires the VBSCRIPT optional feature to be enabled." Failure symptom: `failed to run light.exe`. VBSCRIPT "is being deprecated and may be disabled in future Windows versions."
  Source: https://v2.tauri.app/start/prerequisites/

### Bundle targets: NSIS vs MSI

- "Tauri applications for Windows are either distributed as Microsoft Installers (`.msi` files) using the WiX Toolset v3 or as setup executables (`-setup.exe` files) using NSIS."
  Source: https://v2.tauri.app/distribute/windows-installer/
- **The bundler downloads both toolchains itself.** Read from the bundler source on the `dev` branch:
  - NSIS: `NSIS_URL = "https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip"`, verified by SHA-1, extracted into the tools directory as `NSIS-3.13`; NSIS plugins are downloaded the same way.
  - WiX: `WIX_URL = "https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip"`, verified by SHA-256, extracted as `WixTools-3.14.1`.
  - Tools directory: `dirs::cache_dir()/tauri` (unverified, from memory: on Windows this resolves to `%LOCALAPPDATA%\tauri`), or `<target>/.tauri` when `bundle > useLocalToolsDir` is true.
  - Sources: https://raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri-bundler/src/bundle/windows/nsis/mod.rs , https://raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri-bundler/src/bundle/windows/msi/mod.rs , https://raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri-bundler/src/bundle/windows/util.rs
  - This is from source, not from the docs site, and from `dev` rather than the 2.13.1 tag. **Could not verify** the exact NSIS/WiX versions pinned in 2.13.1; the self-download behaviour is long-standing.
- NSIS is the target to use: no VBSCRIPT dependency, and its default install mode is per-user. Config `bundle.windows.nsis.installMode`: `currentUser` (default; "Install the app by default in a directory that doesn't require Administrator access", metadata under HKCU) or `perMachine` (Program Files, needs admin). Set `"bundle": {"targets": ["nsis"]}`.
  Source: https://raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri-utils/src/config.rs
- WebView2 in the installer: `bundle.windows.webviewInstallMode.type` is `downloadBootstrapper` (default), `embedBootstrapper` (~1.8 MB), `offlineInstaller` (~127 MB), `fixedRuntime`, or `skip`.

### Tray icon

- Cargo feature name: **`tray-icon`**.

```toml
tauri = { version = "2.0.0", features = [ "tray-icon" ] }
```

```rust
use tauri::tray::TrayIconBuilder;

tauri::Builder::default()
    .setup(|app| {
        let tray = TrayIconBuilder::new().build(app)?;
        Ok(())
    })
```

```rust
let tray = TrayIconBuilder::new()
  .icon(app.default_window_icon().unwrap().clone())
  .build(app)?;
```

- "By default the menu is displayed on both left and right clicks." Use `show_menu_on_left_click(false)` to change that. JS API: `import { TrayIcon } from '@tauri-apps/api/tray'`.
- The tauri 2.13.1 feature list on crates.io includes `tray-icon`, `devtools`, `image-ico`, `image-png`, `custom-protocol`.
  Source: https://v2.tauri.app/learn/system-tray/

### Pointing the window at an external http://127.0.0.1 URL

- The window config field `app.windows[].url` is a `WebviewUrl`, which has an `External(Url)` variant: "An external URL. Must use either the `http` or `https` schemes." So `"url": "http://127.0.0.1:PORT"` is valid in `tauri.conf.json`.
- To choose the port at runtime, set `"create": false` on the window config and build the window in `setup`. The config doc shows this pattern:

```rust
tauri::Builder::default()
  .setup(|app| {
    tauri::WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?.build()?;
    Ok(())
  });
```

- Sketch for a runtime URL (not copied from docs; API names from the config source): `tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::External("http://127.0.0.1:PORT".parse().unwrap())).build()?`.
- `build.devUrl` is "The URL to load in development" (a dev server such as Vite).
- Pages loaded from an external URL get **no Tauri IPC by default**: "By default the API is only accessible to bundled code shipped with the Tauri App. To allow remote sources access to certain Tauri Commands it is possible to define this in the capability configuration file." Example:

```json
{
  "$schema": "../gen/schemas/remote-schema.json",
  "identifier": "remote-tag-capability",
  "windows": ["main"],
  "remote": {
    "urls": ["https://*.tauri.app"]
  },
  "platforms": ["iOS", "android"],
  "permissions": ["nfc:allow-scan", "barcode-scanner:allow-scan"]
}
```

- **Could not verify** the exact `remote.urls` pattern for `http://127.0.0.1:<port>`. If the Saraswati UI talks to its Rust server only over HTTP, no capability is needed and the web UI stays testable in a plain browser.
  Sources: https://raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri-utils/src/config.rs , https://v2.tauri.app/security/capabilities/

### Sidecar

- Declare in `tauri.conf.json`: `"bundle": {"externalBin": ["binaries/my-sidecar"]}`. The file on disk must carry the target triple suffix: `src-tauri/binaries/my-sidecar-x86_64-pc-windows-msvc.exe` on this machine. `rustc --print host-tuple` prints the triple.
- Run from Rust via `tauri-plugin-shell`:

```rust
use tauri_plugin_shell::ShellExt;
use tauri_plugin_shell::process::CommandEvent;
use tauri::Emitter;
# let app: tauri::AppHandle = todo!();
let sidecar_command = app.shell().sidecar("my-sidecar").unwrap();
let (mut rx, mut child) = sidecar_command
  .spawn()
  .expect("Failed to spawn sidecar");
```

- Alternative that avoids the plugin: run the HTTP server in-process (the Tauri binary and the server are both Rust), or spawn with `std::process::Command`. Not from docs; a design note.
  Source: https://v2.tauri.app/develop/sidecar/

---

## 8. Rust crates

Versions from the crates.io API on 2026-12-13 (`max_stable_version`). All MSRVs are at or below Rust 1.100.1.

| Crate | Version | Date | MSRV | Notes |
|---|---|---|---|---|
| tokio | 1.54.2 | 2026-12-11 | 1.85 | |
| axum | 0.8.9 | 2026-04-14 | 1.80 | see notes |
| reqwest | 0.13.5 | 2026-09-08 | 1.85 | **0.13 changed TLS default**, see notes |
| serde | 1.0.230 | 2026-12-08 | 1.71 | |
| serde_json | 1.0.157 | 2026-12-07 | 1.71 | |
| rusqlite | 0.44.0 | 2026-12-10 | 1.89 | `bundled` feature present |
| sysinfo | 0.40.5 | 2026-11-30 | 1.95 | new `gpu` feature in 0.40 |
| nvml-wrapper | 0.13.0 | 2026-08-31 | 1.60 | works on Windows via `nvml.dll` |
| clap | 4.6.10 | 2026-11-24 | 1.85 | |
| rmcp | 3.13.0 | 2026-12-09 | 1.88 | official MCP SDK, see below |
| rmcp-macros | 3.13.0 | 2026-12-09 | 1.88 | |
| schemars | 1.2.3 | 2026-10-12 | 1.74 | used by rmcp tool schemas |

Source: https://crates.io/api/v1/crates/<name>

### axum 0.8

- 0.8.0 breaking changes (changelog): path parameter syntax changed from `/:single` and `/*many` (unverified, from memory: the new syntax is `/{single}` and `/{*many}`; the changelog line was truncated in the fetch); `Sync` required for all handlers and services; `Host` extractor moved to `axum-extra`; `axum::extract::ws::Message` uses `Bytes`; `serve` is generic over listener and IO types; `Option<Path<T>>` no longer swallows all errors.
- The `main` branch changelog has an "Unreleased" section with further breaking changes (e.g. `tower-log` no longer a default feature), so a 0.9 is pending. Pin `axum = "0.8"`.
- Features: `default, form, http1, http2, json, macros, matched-path, multipart, original-uri, query, tokio, tower-log, tracing, ws`.
  Source: https://raw.githubusercontent.com/tokio-rs/axum/main/axum/CHANGELOG.md

### reqwest 0.13

Breaking changes in 0.13.0 (verbatim):

> - `rustls` is now the default TLS backend, instead of `native-tls`.
> - `rustls` crypto provider defaults to aws-lc instead of _ring_. (`rustls-no-provider` exists if you want a different crypto provider)
> - `rustls-tls` has been renamed to `rustls`.
> - rustls roots features removed, `rustls-platform-verifier` is used by default.
> - `native-tls` now includes ALPN. To disable, use `native-tls-no-alpn`.
> - `query` and `form` are now crate features, disabled by default.

Source: https://raw.githubusercontent.com/seanmonstar/reqwest/master/CHANGELOG.md

Windows consequence: the default pulls in `aws-lc-rs`, whose Windows build requirements for `x86_64-pc-windows-msvc` are "C/C++ Compiler & *NASM". "NASM is recommended on x86-64 but can be avoided using prebuilt NASM objects", which are used only when no NASM is found **and** "Either the `AWS_LC_SYS_PREBUILT_NASM` environment variable is set to `1`, or the `prebuilt-nasm` feature is enabled".
Source: https://raw.githubusercontent.com/aws/aws-lc-rs/main/book/src/requirements/windows.md

NASM is not installed on this machine. Options:

1. `reqwest = { version = "0.13", default-features = false, features = ["json", "stream", "native-tls", "query"] }` (SChannel on Windows, no extra build tools). Recommended.
2. Keep rustls and set `AWS_LC_SYS_PREBUILT_NASM=1` in the build environment.
3. No TLS at all for the Ollama client (localhost HTTP only); TLS is still needed for Hugging Face downloads.

**Could not verify** by building: whether a default `reqwest 0.13` build fails or silently succeeds on this machine without NASM. The first cargo build will show it.

Features list for 0.13.5: `blocking, brotli, charset, cookies, default, default-tls, deflate, form, gzip, hickory-dns, http2, http3, json, multipart, native-tls, native-tls-no-alpn, native-tls-vendored, query, rustls, rustls-no-provider, socks, stream, system-proxy, zstd`.

### rusqlite 0.44

- "`bundled` uses a bundled version of SQLite. This is a good option for cases where linking to SQLite is complicated, such as Windows."
- With `bundled`, "`libsqlite3-sys` will use the cc crate to compile SQLite ... currently SQLite 3.55.0 (as of `rusqlite` 0.44.0 / `libsqlite3-sys` 0.41.0)". MSVC is present, so this builds without extra installs.
- Also available: `bundled-full`, `modern_sqlite`, `backup`, `hooks`, `vtab`, `serialize`.
- Three releases in one month (0.42.0 on 2026-11-11, 0.43.0 on 2026-11-15, 0.44.0 on 2026-12-10). **Could not verify** the breaking changes between them (release notes not read). Pin the exact minor version.
  Sources: https://raw.githubusercontent.com/rusqlite/rusqlite/master/README.md , https://api.github.com/repos/rusqlite/rusqlite/releases

### sysinfo 0.40

- 0.40.0: "Add new `gpu` feature", "Add new `Process::gpu_usage` and `Process::gpu_memory` API", "Add new `GPUs` API". Removed: `IS_SUPPORTED_SYSTEM`, `set_open_files_limit`, `list[_mut]` methods for `Users`, `Components`, `Disks`, and `Networks::list`. `Networks` interface names are now `OsString`.
- 0.40.1: "Windows: `System::load_average` now returns `Err(Error::Unsupported)`."
- Features: `component, disk, gpu, multithread, network, serde, system, user` (plus platform-specific ones).
- **Could not verify** what the new `GPUs` API reports for NVIDIA cards on Windows (total and free VRAM). Keep nvml-wrapper as the VRAM source until that is tested.
  Source: https://raw.githubusercontent.com/GuillaumeGomez/sysinfo/main/CHANGELOG.md

### nvml-wrapper 0.13

- Works on Windows. The library is loaded at runtime with `libloading`: `const LIB_PATH: &str = "nvml.dll";` on Windows (`libnvidia-ml.so.1` on Linux). "By default, initialization looks for "libnvidia-ml.so" on linux and "nvml.dll" on Windows. These default names should work for default installs".
- `Nvml::init` "can return an error if NVML isn't present, making it possible to drop NVIDIA-related features in your code at runtime on systems that don't have relevant hardware." Call it once and keep the instance.
- Custom path: `Nvml::builder().lib_path(OsStr::new("...")).init()`.
- "currently supports NVML version 12. Each new version of NVML is guaranteed to be backwards-compatible according to NVIDIA".
- Features: `default, legacy-functions, serde`. No build-time dependency on the NVIDIA SDK.
- **Could not verify** where driver 621.01 places `nvml.dll` (unverified, from memory: `C:\Windows\System32\nvml.dll`, which is on the default DLL search path). If `Nvml::init` fails, fall back to parsing `nvidia-smi --query-gpu=... --format=csv`.
  Sources: https://raw.githubusercontent.com/rust-nvml/nvml-wrapper/main/README.md , https://raw.githubusercontent.com/rust-nvml/nvml-wrapper/main/nvml-wrapper/src/lib.rs

### tokio, serde, clap

No breaking-change notes found or needed; all are on their long-running 1.x / 4.x lines. clap 4.6.10 uses edition 2024 with MSRV 1.85.

### rmcp (official Rust MCP SDK)

- Repository: https://github.com/modelcontextprotocol/rust-sdk . Current release tag **rmcp-v3.13.0** (2026-12-09); previous rmcp-v3.12.1 (2026-12-02). Edition 2024, MSRV 1.88.
- This is a major jump from the 0.x line. README: "**Migrating to 3.x?** See the migration guide (https://github.com/modelcontextprotocol/rust-sdk/discussions/969) for breaking changes and upgrade instructions." Code written against 0.x examples will not compile.
- "This SDK implements the stable MCP **`2026-07-28`** specification" and also targets `2025-11-25`.
- The legacy two-endpoint HTTP+SSE transport (`2024-11-05`) is "intentionally not provided". Servers that only speak it need a proxy.

Feature flags (from `crates/rmcp/Cargo.toml` on main):

- `default = ["base64", "chrono", "macros", "server"]`
- `client`
- `server` (pulls `transport-async-rw`, `schemars`)
- `macros` (`#[tool]`, `#[tool_router]`)
- `transport-io` : stdio for client and server (`tokio/io-std`)
- `transport-child-process` : client spawns a server and talks over its stdio (`tokio/process`, `process-wrap`); implies `client`
- `transport-streamable-http-client-reqwest` : Streamable HTTP client on reqwest; implies `transport-streamable-http-client`, `client`
- `reqwest` = `reqwest?/rustls`; `reqwest-native-tls` = `reqwest?/native-tls`; `reqwest-tls-no-provider`
- `transport-streamable-http-server` : Tower service for the server side
- `which-command`, `auth`, `elicitation`, `schemars`, `tower`, `transport-worker`

Transport table from the README:

| Transport | Feature(s) | Notes |
|---|---|---|
| stdio | `transport-io` (client + server) | Communicate over `stdin`/`stdout` |
| Child process (client) | `transport-child-process` | Spawn a server binary and talk to it over its stdio |
| Streamable HTTP (server) | `transport-streamable-http-server` | Tower service |
| Streamable HTTP (client) | `transport-streamable-http-client-reqwest` | Built on `reqwest` |
| Worker / in-process | `transport-worker` | |

Suggested Cargo lines for Saraswati (assembled from the feature list; not copied from docs):

- Client: `rmcp = { version = "3.13", default-features = false, features = ["client", "transport-child-process", "transport-streamable-http-client-reqwest", "reqwest-native-tls"] }`. The example crate uses `"reqwest"` (rustls + aws-lc, see the NASM note above); `reqwest-native-tls` avoids that. **Could not verify** by building that this feature combination compiles.
- Tiny stdio server: `rmcp = { version = "3.13", features = ["server", "macros", "transport-io"] }` plus `schemars = "1"`, `serde`, `tokio` with `macros, rt-multi-thread, io-std`.

The example client crate at the tag uses: `features = ["client", "reqwest", "transport-streamable-http-client-reqwest", "transport-child-process", "tower", "auth"]`. The example server crate uses: `features = ["server", "macros", "client", "transport-io", "transport-streamable-http-server", "auth", "elicitation", "request-state", "schemars", "skills-fs"]`.

#### Client over stdio child process (verbatim, `examples/clients/src/git_stdio.rs` at rmcp-v3.13.0)

```rust
use rmcp::{
    RmcpError,
    model::CallToolRequestParams,
    service::ServiceExt,
    transport::{ConfigureCommandExt, TokioChildProcess},
};
use tokio::process::Command;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[allow(clippy::result_large_err)]
#[tokio::main]
async fn main() -> Result<(), RmcpError> {
    // Initialize logging
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("info,{}=debug", env!("CARGO_CRATE_NAME")).into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();
    let client = ()
        .serve(
            TokioChildProcess::new(Command::new("uvx").configure(|cmd| {
                cmd.arg("mcp-server-git");
            }))
            .map_err(RmcpError::transport_creation::<TokioChildProcess>)?,
        )
        .await?;

    // or serve_client((), TokioChildProcess::new(cmd)?).await?;

    // Initialize
    let server_info = client.peer_info();
    tracing::info!("Connected to server: {server_info:#?}");

    // List tools
    let tools = client.list_tools(Default::default()).await?;
    tracing::info!("Available tools: {tools:#?}");

    // Call tool 'git_status' with arguments = {"repo_path": "."}
    let tool_result = client
        .call_tool(
            CallToolRequestParams::new("git_status").with_arguments(
                serde_json::json!({ "repo_path": "." })
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        )
        .await?;
    tracing::info!("Tool result: {tool_result:#?}");
    client.cancel().await?;
    Ok(())
}
```

Source: https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.13.0/examples/clients/src/git_stdio.rs

Windows note (inferred, not in the docs): `Command::new("npx")` or `"uvx"` resolves `.exe` only; `npx` on Windows is `npx.cmd`, so spawn `cmd /c npx ...` or resolve the full path (the `which-command` feature exists for path resolution).

#### Client over Streamable HTTP (verbatim, `examples/clients/src/streamable_http.rs` at rmcp-v3.13.0)

```rust
use anyhow::Result;
use rmcp::{
    ClientLifecycleMode, ClientServiceExt,
    model::{
        CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, ProtocolVersion,
    },
    transport::StreamableHttpClientTransport,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("info,{}=debug", env!("CARGO_CRATE_NAME")).into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();
    let transport = StreamableHttpClientTransport::from_uri("http://localhost:8000/mcp");
    let client_info = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("streamable-http-client", "0.0.1"),
    );
    let client = client_info
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Auto {
                preferred_versions: vec![ProtocolVersion::V_2026_07_28],
                legacy_version: Some(ProtocolVersion::V_2025_11_25),
            },
        )
        .await
        .inspect_err(|e| {
            tracing::error!("client error: {:?}", e);
        })?;

    let server_info = client.peer_info();
    tracing::info!("Connected to server: {server_info:#?}");

    let tools = client.list_tools(Default::default()).await?;
    tracing::info!("Available tools: {tools:#?}");

    let tool_result = client
        .call_tool(CallToolRequestParams::new("increment"))
        .await?;
    tracing::info!("Tool result: {tool_result:#?}");
    client.cancel().await?;
    Ok(())
}
```

Source: https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.13.0/examples/clients/src/streamable_http.rs

Lifecycle note from the README: "`serve()` uses the legacy MCP lifecycle: the client sends `initialize`, receives the negotiated server information, and then sends `notifications/initialized`." `serve_with_lifecycle` with `ClientLifecycleMode::Auto` probes the newer `server/discover` lifecycle and falls back "when a legacy server reports that server/discover is not implemented or does not respond within 10 seconds". For third-party stdio servers of unknown age, plain `serve()` is the conservative choice.

"The client allows up to 16 ordinary http POSTs at once. Configure this with `StreamableHttpClientTransportConfig::with_uri(url).max_concurrent_requests(n)`".

#### Tiny stdio server (verbatim, `examples/servers/src/calculator_stdio.rs` and `common/calculator.rs` at rmcp-v3.13.0)

```rust
use anyhow::Result;
use common::calculator::Calculator;
use rmcp::{ServiceExt, transport::stdio};
use tracing_subscriber::{self, EnvFilter};
mod common;

/// npx @modelcontextprotocol/inspector cargo run -p mcp-server-examples --example servers_calculator_stdio
#[tokio::main]
async fn main() -> Result<()> {
    // Initialize the tracing subscriber with file and stdout logging
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive(tracing::Level::DEBUG.into()))
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    tracing::info!("Starting Calculator MCP server");

    // Create an instance of our calculator router
    let service = Calculator.serve(stdio()).await.inspect_err(|e| {
        tracing::error!("serving error: {:?}", e);
    })?;

    service.waiting().await?;
    Ok(())
}
```

```rust
#![allow(dead_code)]

use rmcp::{handler::server::wrapper::Parameters, schemars, tool, tool_router};

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct SumRequest {
    #[schemars(description = "the left hand side number")]
    pub a: i32,
    pub b: i32,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct SubRequest {
    #[schemars(description = "the left hand side number")]
    pub a: i32,
    #[schemars(description = "the right hand side number")]
    pub b: i32,
}

#[derive(Debug, Clone)]
pub struct Calculator;

#[tool_router(server_handler)]
impl Calculator {
    #[tool(description = "Calculate the sum of two numbers")]
    fn sum(&self, Parameters(SumRequest { a, b }): Parameters<SumRequest>) -> String {
        (a + b).to_string()
    }

    #[tool(description = "Calculate the difference of two numbers")]
    fn sub(&self, Parameters(SubRequest { a, b }): Parameters<SubRequest>) -> String {
        (a - b).to_string()
    }
}
```

Sources: https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.13.0/examples/servers/src/calculator_stdio.rs , https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/rmcp-v3.13.0/examples/servers/src/common/calculator.rs

Server notes from the README: a stdio server must log to **stderr** (stdout is the protocol channel; the example does this with `.with_writer(std::io::stderr)`). "For a server, `serve()` waits for peer input that establishes the protocol lifecycle ... Running the executable alone in a terminal can leave this await pending because no client has sent protocol messages yet." "Tokio's stdin uses a blocking read that cannot be cancelled, so runtime shutdown may still wait for input or EOF".

The README on `main` was read rather than the README at the tag; the three examples above are from the tag.

---

## 9. PyTorch, Unsloth, bitsandbytes on Windows (RTX 50-series)

### PyTorch

- Current stable: **2.15.0** (PyPI upload 2026-10-28; pytorch.org shows "Stable (2.15.0)").
- Windows pip commands from the pytorch.org selector data:
  - CUDA 13.2: `pip3 install torch torchvision --index-url https://download.pytorch.org/whl/cu132`
  - CUDA 13.4: `pip3 install torch torchvision --index-url https://download.pytorch.org/whl/cu134`
  - CPU: `pip3 install torch torchvision` (the default PyPI wheel on Windows)
  - "ROCm is not available on Windows". Nightly adds cu135.
- **The stable CUDA indexes are now cu132 and cu134.** cu128, cu129, and cu130 are no longer built for 2.15.0. Windows wheels for 2.15.0 in the wheel index: `+cpu`, `+cu132`, `+cu134`, `+xpu`, for cp311, cp312, cp313, cp314, cp314t, cp315, cp315t.
- Newest Windows wheel per older index: cu126 → 2.14.1, cu128 → 2.11.0, cu129 → 2.9.0, cu130 → 2.14.1, cu132 → 2.15.0. The `cu135` stable index returns 403 (nightly only).
- Python: PyPI metadata says `requires_python >=3.11`; the pytorch.org page text still says "Currently, PyTorch on Windows only supports Python 3.10-3.14". The wheels (cp311 to cp315) are the ground truth: **Python 3.11 or newer**.
- The CUDA runtime is bundled in the wheels; no CUDA Toolkit install. The driver (621.01, CUDA 13.5) is newer than both cu132 and cu134.
- **Could not verify** on pytorch.org an explicit statement that the cu132/cu134 Windows wheels include `sm_120` (Blackwell / RTX 50-series) kernels. Supporting evidence: bitsandbytes' own build table lists sm120 for Windows CUDA 13.0 to 13.5, and Unsloth's docs describe Blackwell support. Check with `torch.cuda.get_arch_list()` after install.
  Sources: https://pytorch.org/get-started/locally/ (raw HTML, selector JSON) , https://pypi.org/pypi/torch/json , https://download.pytorch.org/whl/torch/ , https://download.pytorch.org/whl/cu132/torch/

### Unsloth

- Current: **unsloth 2026.12.8** (2026-12-12), `unsloth_zoo` 2026.12.6 (2026-12-11). Pure-Python wheel, `requires_python <3.15,>=3.9`.
- **Version pins that change the build** (PyPI `requires_dist`):
  - `torch<2.15.0,>=2.4.0`: Unsloth does **not** accept the current stable torch 2.15.0. Use torch **2.14.1**, which has Windows wheels on cu126, cu130, and cu132.
  - `transformers ... <=5.18.0,>=4.52.4` (current transformers is 5.27.1, so it will be held back).
  - `bitsandbytes!=0.46.0,!=0.48.0,>=0.45.5`
  - `xformers>=0.0.27.post2` on win32 AMD64
  - `triton-windows` on win32 AMD64 (current 3.9.0.post30, wheels for cp311 and cp312-abi3)
- Native Windows status per the docs page "Install Unsloth on Windows": "For **Unsloth Core** on Windows, choose Conda, Docker, or WSL below. If PyTorch is already installed, `pip install unsloth` may be enough." Method #1 "Windows via Conda" is a native (non-WSL) route:

```
conda create --name unsloth_env python==3.12 -y
conda activate unsloth_env
```

```bash
pip3 install torch torchvision torchaudio --index-url https://download.pytorch.org/whl/cu130
```

```
pip install unsloth
```

  "Change `130` to your CUDA version - ensure the version exists and matches your CUDA driver version." The page's sample output shows `Torch: 2.10.0+cu130. CUDA: 8.6. CUDA Toolkit: 13.0. Triton: 3.6.0` and `Xformers = 0.0.34` on Windows.
- So native Windows is documented and supported through Conda + pip. A **uv venv instead of Conda is not documented** for Windows; **could not verify** it, though the "pip install unsloth may be enough" sentence suggests it works once torch is installed. Proposed, untested: `uv venv --python 3.12`, then `uv pip install torch==2.14.1 torchvision --index-url https://download.pytorch.org/whl/cu132`, then `uv pip install unsloth`. The docs' Miniconda step runs a silent installer, which is per-user by default (unverified, from memory).
- "currently vLLM does not support Windows directly but only via WSL or Linux" (affects GRPO).
- Docker and WSL are the other documented routes; neither is installed on this machine. For Blackwell / 50-series the docs point to the same `unsloth/unsloth` Docker image and a Blackwell blog post.
- Unsloth Studio / Desktop is a separate app: `irm https://unsloth.ai/install.ps1 | iex` or `winget install --id UnslothAI.Unsloth -e`; launch with `unsloth studio`. **Could not verify** whether its installer needs admin. Not needed for Saraswati.
- The sample script on the page sets `dataset_num_proc = 1`; the page gives no explanation.
- xformers 0.0.36 on PyPI ships only `xformers-0.0.36-py3-none-any.whl` and an sdist (no `win_amd64` wheel). **Could not verify** whether that wheel carries CUDA kernels or what it does on Windows; Unsloth falls back when xformers is unavailable (its banner prints `FA [Xformers = ...]`).
  Sources: https://unsloth.ai/docs/get-started/install/windows-installation.md , https://pypi.org/pypi/unsloth/json , https://pypi.org/pypi/xformers/json , https://pypi.org/pypi/triton-windows/json

### bitsandbytes

- Current: **0.51.0** (2026-12-11). PyPI ships `bitsandbytes-0.51.0-py3-none-win_amd64.whl` (also `win_arm64`, Linux x86-64/aarch64, macOS arm64). Requires `torch<3,>=2.6`, Python >= 3.10.
- Native Windows is supported with prebuilt wheels. Build table from the docs (PyPI packages):

| OS | CUDA Toolkit | Host compiler | Targets |
|---|---|---|---|
| Windows x86-64 | 11.8, 12.4 - 12.6 | MSVC 19.43+ (VS2022) | sm60, sm70, sm75, sm80, sm86, sm89, sm90 |
| Windows x86-64 | 12.8 | MSVC 19.43+ (VS2022) | sm70, sm75, sm80, sm86, sm89, sm90, sm100, sm120 |
| Windows x86-64 | 13.0 - 13.5 | MSVC 19.43+ (VS2022) | sm75, sm80, sm86, sm89, sm90, sm100, sm120 |

- sm120 (RTX 50-series) is covered for CUDA 12.8 and 13.0 to 13.5 builds, so it matches torch cu130/cu132/cu134. Install with `pip install bitsandbytes`; check with `python -m bitsandbytes`.
- Building from source on Windows needs Visual Studio C++, CMake >= 3.22.1, and the CUDA Toolkit; not needed when the wheel works.
  Sources: https://raw.githubusercontent.com/bitsandbytes-foundation/bitsandbytes/main/docs/source/installation.mdx , https://pypi.org/pypi/bitsandbytes/json

### Other Python packages seen (PyPI, 2026-12-13)

transformers 5.27.1 (Python >= 3.11), peft 0.22.0, huggingface-hub 2.7.0, gguf 0.19.0, triton-windows 3.9.0.post30.

### Environment plan implied by the pins

- Fine-tune venv: Python 3.12, torch 2.14.1+cu132 (or +cu130 to match the Unsloth docs literally), unsloth 2026.12.8, bitsandbytes 0.51.0, transformers <= 5.18.0.
- GGUF conversion venv (section 3): Python 3.12, torch 2.11.0 CPU, transformers 4.57.6 per llama.cpp requirements.
- Keep them separate; the pins conflict.

---

## 10. Open items (could not verify)

| # | Item | Why it matters | How to close it |
|---|---|---|---|
| 1 | Ollama: are streamed `tool_calls` entries always complete, and when is `tool_calls[].id` set | client parser design | one streamed tool-call request against a local model, log raw NDJSON |
| 2 | Ollama: whether the MLX (CUDA) zip is needed | 927 MB extra download | check `runner` in `/api/ps` for the models Saraswati ships with |
| 3 | llama.cpp: default port 9931 at tag b12977 (read from master README) | port collisions, health checks | always pass `--port`; confirm with `llama-server --help` |
| 4 | llmfit `cargo install` support | alternative install route | not needed; use the signed zip |
| 5 | uv vs the Microsoft Store Python stub | wrong interpreter picked | always pass `--python 3.12` after `uv python install 3.12` |
| 6 | TypeScript 7 compatibility with lint/test tooling | frontend build | use the Vite template's pinned range; run `tsc --noEmit` early |
| 7 | Tauri: NSIS/WiX versions pinned in 2.13.1 (read from `dev`); tools cache path | offline builds | first `tauri build` logs the download URLs |
| 8 | Tauri: `remote.urls` pattern for `http://127.0.0.1:<port>` | only if the UI needs Tauri IPC | avoid by using HTTP to the Rust server only |
| 9 | reqwest 0.13 default build without NASM on this machine | first cargo build may fail | use `native-tls` feature or `AWS_LC_SYS_PREBUILT_NASM=1` |
| 10 | rmcp feature combination with `reqwest-native-tls` | compile failure | `cargo check` on a scratch crate |
| 11 | rusqlite 0.42 to 0.44 breaking changes | API drift from older examples | read https://github.com/rusqlite/rusqlite/releases before coding |
| 12 | sysinfo `GPUs` API output for NVIDIA on Windows | could replace nvml-wrapper | small test binary |
| 13 | Location of `nvml.dll` with driver 621.01 | `Nvml::init` failure | test; fall back to `nvidia-smi` CSV |
| 14 | torch cu132/cu134 Windows wheels include sm_120 | RTX 5060 Ti training | `python -c "import torch; print(torch.cuda.get_arch_list())"` |
| 15 | Unsloth in a uv venv (no Conda) on native Windows | no-admin Python route | try in a throwaway venv |
| 16 | xformers 0.0.36 `py3-none-any` wheel behaviour on Windows | Unsloth attention backend | `python -m xformers.info` |
