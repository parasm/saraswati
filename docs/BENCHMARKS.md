# Benchmarks

Measured on this PC on 2026-12-13 and 14 with `saraswati bench` (RTX 5060 Ti 16 GB, Ryzen 7
9700X, 32 GB DDR5 running at 4800 MT/s, Windows 10, desktop session running). Results are
stored in SQLite; `saraswati bench --report` prints these tables from the stored rows, and
"Benchmark now" on the Models screen adds to them. Thinking was switched off for every run so
the models are compared on the same footing.

## Defaults chosen from these numbers

| Role | Model | Why |
|---|---|---|
| **Daily driver (the default model)** | `gemma4:12b-it-qat` at 64k context | 53 tokens/s; passed every multi-step task in four rounds (32/32) and 10/10 tool cases; reads images; its context is almost free in memory (see below) |
| Small and fast | `qwen3.5:4b-q4_K_M` at 32k | 111 tokens/s, loads in 3 seconds; 23/24 multi-step tasks; the base for fine-tuning |
| Strongest, all on the GPU | `bonsai-2:27b` at 32k | A 27B model in 9.5 GB; 44 tokens/s; 32/32 multi-step tasks |
| Newest and strongest, large for this PC | `qwen4-35b-a3b` (llama.cpp, experts of 26 layers in RAM, lookup table on disk) at 32k | 47 tokens/s; 8/8 and 10/10; holds about 15 GB of system RAM and 13 GB of the card while loaded (added 2026-12-14, see below) |
| Strongest overall | `qwen3.6-35b-a3b` (llama.cpp, experts of 24 layers in RAM) at 32k | 58 tokens/s when the CPU is otherwise idle; 8/8 and 10/10; needs about 10 GB of system RAM while loaded |
| Alternative daily driver | `qwen3.5:9b-q4_K_M` at 64k | Faster (69 tokens/s) but missed the same task in all three rounds (21/24) |
| Vision | covered by the daily driver | Every model here except the llama.cpp ones (no projector file downloaded) accepts images |

Change them with `saraswati models default <name>` and `saraswati models set <name> --role ...`.

## Speed and memory

"Model in VRAM" is what the runtime reports for the loaded model. "Peak VRAM" is the whole
card at its busiest during the run, including the desktop, which itself took between 1.2 and
2.7 GB over the night. The card has 16,311 MiB.

| Model | Context | KV cache | Load (s) | First token (ms) | Tokens/s | Prompt tokens/s | Peak VRAM (MiB) | Model in VRAM (MiB) | On GPU |
|---|---|---|---|---|---|---|---|---|---|
| `bonsai-2:27b` | 8192 | f16 | 15.4 | 167 | 45.5 | 281 | 10138 | 8130 | 100% |
| `bonsai-2:27b` | 32768 | f16 | 6.4 | 159 | 44.4 | 287 | 11702 | 9540 | 100% |
| `bonsai-2:27b` | 32768 | q8_0 | 6.3 | 166 | 45.2 | 274 | 12175 | 8671 | 100% |
| `bonsai-2:27b` | 65536 | f16 | 3.0 | 153 | 43.1 | 294 | 14741 | 11620 | 100% |
| `bonsai-2:27b` | 65536 | q8_0 | 3.1 | 180 | 43.7 | 248 | 13441 | 9919 | 100% |
| `gemma4:12b-it-qat` | 8192 | f16 | 14.1 | 5491 | 52.8 | 7 | 9362 | 7611 | 100% |
| `gemma4:12b-it-qat` | 32768 | f16 | 2.8 | 82 | 53.9 | 479 | 9794 | 7659 | 100% |
| `gemma4:12b-it-qat` | 32768 | q8_0 | 4.2 | 103 | 50.5 | 395 | 10958 | 7369 | 100% |
| `gemma4:12b-it-qat` | 65536 | f16 | 6.0 | 96 | 52.6 | 422 | 10521 | 7723 | 100% |
| `gemma4:12b-it-qat` | 131072 | f16 | 3.3 | 98 | 51.6 | 423 | 12353 | 7433 | 100% |
| `qwen3.5:4b-q4_K_M` | 8192 | f16 | 3.3 | 160 | 111.8 | 245 | 5210 | 3209 | 100% |
| `qwen3.5:4b-q4_K_M` | 32768 | f16 | 3.6 | 171 | 111.2 | 231 | 6182 | 4025 | 100% |
| `qwen3.5:9b-q4_K_M` | 8192 | f16 | 5.0 | 132 | 70.8 | 307 | 7834 | 5590 | 100% |
| `qwen3.5:9b-q4_K_M` | 65536 | f16 | 5.3 | 132 | 69.1 | 306 | 9717 | 7326 | 100% |
| `qwen3.5:9b-q4_K_M` | 65536 | q8_0 | 5.7 | 141 | 68.3 | 285 | 10212 | 6584 | 100% |
| `qwen3.5:9b-q4_K_M` | 131072 | f16 | 5.3 | 149 | 67.7 | 267 | 12816 | 9438 | 100% |
| `qwen3.5:9b-q4_K_M` | 131072 | q8_0 | 3.1 | 184 | 67.4 | 217 | 11675 | 7992 | 100% |
| `qwen3.6-35b-a3b` | 32768 | f16 | see note | 495 | 58.0 | 79 | 12147 | not reported | part in RAM |

Reading the table:

- **Every Ollama model is entirely on the GPU at its planned context**, checked from the
  runtime after loading, not assumed.
- **Speed does not depend on the context size** that is merely reserved; it would fall as a
  conversation actually fills it.
- **Load time is disk, then cache.** The 15 and 14 second loads are the first read from the
  SSD; later loads of the same model take 3 to 6 seconds from the file cache.
- **Two odd numbers, left in as measured:** Gemma's 5.5 second first token and 7 prompt
  tokens/s on its very first run are one-time start-up work in the runtime (the next run of
  the same model shows 82 ms and 479). The 35B row's load time was not measured by the
  benchmark, because llama-server was already running; loading it took 10 to 13 seconds in the
  experiment below, with the file already in the file cache.
- **The plan's estimates held or were cautious.** `MODEL_PLAN.md` predicted 5.9 GB for the 4B
  at 32k (measured 4.0 GB for the model), 10.3 GB for the 9B at 64k (7.3 GB), 12.0 GB for
  Bonsai at 32k (9.5 GB). The 1.5 GB "overhead" allowance was generous.

### What context costs (the KV cache)

| Model | Step | Extra VRAM | Per 32k tokens |
|---|---|---|---|
| Qwen3.5 4B | 8k to 32k | 816 MiB | about 1.1 GB (the plan calculated 1.07) |
| Qwen3.5 9B | 8k to 64k, then 64k to 128k | 1,736 MiB, then 2,112 MiB | about 1.0 GB |
| Bonsai 2 27B | 8k to 32k, then 32k to 64k | 1,410 MiB, then 2,080 MiB | about 1.9 to 2.1 GB (calculated 2.15) |
| Gemma 4 12B | 8k to 128k | none to speak of (7,433 to 7,723 MiB at every size) | close to zero |

Gemma 4 keeps a short sliding window on most of its layers and Ollama allocates it that way,
so the condition in the model plan ("fits if the runtime trims the cache") is met. That is why
the daily driver is set to 64k: it costs nothing here.

### KV cache at q8_0

Ollama's `OLLAMA_KV_CACHE_TYPE=q8_0` (a setting of the whole runtime; `saraswati runtime set
--kv-cache q8_0`, then `runtime restart`) stores the conversation memory at 8 bits instead of 16.

| Model and context | f16 | q8_0 | Saved | Tokens/s f16 / q8_0 | Tool cases | Multi-step tasks |
|---|---|---|---|---|---|---|
| Qwen3.5 9B at 64k | 7,326 MiB | 6,584 MiB | 742 MiB | 69.1 / 68.3 | 10/10 | not run |
| Qwen3.5 9B at 128k | 9,438 MiB | 7,992 MiB | 1,446 MiB | 67.7 / 67.4 | 10/10 | not run |
| Bonsai 2 27B at 32k | 9,540 MiB | 8,671 MiB | 869 MiB | 44.4 / 45.2 | 10/10 | 8/8 |
| Bonsai 2 27B at 64k | 11,620 MiB | 9,919 MiB | 1,701 MiB | 43.1 / 43.7 | 10/10 | not run at 64k |
| Gemma 4 12B at 32k | 7,659 MiB | 7,369 MiB | 290 MiB | 53.9 / 50.5 | 10/10 | 8/8 |

It saves 0.7 to 1.7 GB at large contexts with no loss of speed and no change in these tests.
**It is left off by default**, because nothing in the plan needs the memory: every model fits
at its context with f16. Turn it on to run Bonsai at 64k with headroom (13.4 GB peak instead
of 14.7 GB, which is 90% of the card) or the 9B at 128k. llama.cpp's own documentation warns
that heavier KV quantization (q4_0) can hurt tool calling; that was not tested.

## Tool calling: ten single-call cases

The brief's test: ten requests, each offered all ten built-in tools; a case passes when the
reply is a valid call to the right tool with the right arguments (or, for one case, no call
at all). Tools are offered, not executed.

| Model | Passed | Valid call | Right tool | Right arguments | Failed |
|---|---|---|---|---|---|
| `bonsai-2:27b` | **10/10** | 10 | 10 | 10 | none |
| `gemma4:12b-it-qat` | **10/10** | 10 | 10 | 10 | none |
| `qwen3.5:4b-q4_K_M` | **9/10** | 10 | 9 | 9 | "open this website in my browser": chose `launch_app` instead of `open` |
| `qwen3.5:9b-q4_K_M` | **10/10** | 10 | 10 | 10 | none |
| `qwen3.6-35b-a3b` | **10/10** | 10 | 10 | 10 | none |

Before the `apps` tools were added (eight tools offered) all four Ollama models scored 10/10.
This test is too easy to choose between current models, which is why the next one exists.

The open issues in Ollama's tracker for Qwen3.5 and Gemma 4 tool calling (see
`LANDSCAPE.md`) did not show up in any of these runs on Ollama 0.40.22.

## Tool calling: eight multi-step tasks through the real agent loop

Not in the brief; added because the ten cases could not separate the models. Each task runs
in a throwaway sandbox with approvals given: count files and read one; find the file that
mentions something and read it; compare numbers in two files; read a list and write it
sorted; be refused a file outside the sandbox and say so without inventing its contents;
answer a question that needs no tool without calling one; read a 400-line file and quote its
last line; run a program and report its output.

| Model | Rounds | Passed | What it missed |
|---|---|---|---|
| `gemma4:12b-it-qat` | 4 (one with q8_0 KV) | **32/32** | nothing |
| `bonsai-2:27b` | 4 (one with q8_0 KV) | **32/32** | nothing |
| `qwen3.6-35b-a3b` | 1 | **8/8** | nothing |
| `qwen3.5:4b-q4_K_M` | 3 | **23/24** | once gave up on a file after a wrong path instead of retrying |
| `qwen3.5:9b-q4_K_M` | 3 | **21/24** | every round: asked "What is the capital of France? Answer in one word", it answered "France" |
| `qwen3.5-2b-hf` (2B, from Hugging Face) | 1 | **6/8** | did not give the file count; did not write the sorted file |

Time for the eight tasks: 4B 18 s, 9B 27 s, Gemma 35 s, Bonsai 48 s, 35B 81 s.

This is what decided the daily driver. The 9B is faster than Gemma, but it failed the same
simple task every time, and a daily driver should not. Three or four rounds of eight tasks is
still a small sample: treat one-task differences between Gemma, Bonsai and the 35B as noise.

## The 35B mixture-of-experts model (experts in system RAM)

`Qwen3.6-35B-A3B-UD-Q4_K_M.gguf` is 22.1 GB, far more than the card holds. Under llama.cpp's
`llama-server`, `--n-cpu-moe N` keeps the expert blocks of the first N of its 40 layers in
system RAM and everything else on the GPU. At 32k context:

| Experts in RAM for | Tokens/s (200-word answer) | VRAM used (whole card) | Verdict |
|---|---|---|---|
| 30 layers | 22.0 | 9,388 MiB | Too much on the CPU |
| **24 layers** | **36.8, and 58.0 in the benchmark run** | **12,157 MiB** | **Chosen** |
| 20 layers | 25.1 | 13,989 MiB | The card is nearly full and it gets slower, not faster |

- The two figures for 24 layers are both real. The 58 was measured with nothing else using
  the CPU; the 36.8 while other work was running. This model's speed depends on the CPU and
  on memory bandwidth in a way the all-GPU models' speed does not.
- **System RAM is the constraint.** While it is loaded, Windows reported about 600 MiB of
  completely free memory (the rest is the model's file kept in the cache). It works, but
  with a browser full of tabs it will start to page. Enabling the RAM's rated speed in the
  BIOS (it runs at 4800 instead of 6000 MT/s) should help this model more than any other.
- Loading takes 10 to 13 seconds with the file in the cache; the first load after a reboot
  reads 22 GB from the SSD and will take longer (not measured).
- Using it stops whatever Ollama has loaded, and the other way round: one model at a time.
- A newer llama.cpp option, `--moe-cache-mib`, keeps frequently used experts in a GPU cache;
  it was not tried.

The brief's lead said this model "wants 32 GB or more of system RAM". On 31.1 GiB with a
desktop running it runs well when the PC is otherwise quiet, and is the best model here by
these tests. It is not the default because of the RAM pressure.

## Qwen4 35B-A3B (added 2026-12-14)

`saraswati bench qwen4-35b-a3b`, thinking off, 32,768 tokens of context, started with
`--n-cpu-moe 26 --load-mode mmap --lazy-mode on` (DECISIONS D-027 has the other settings
tried):

| Model | Context | Load (s) | First token (ms) | Tokens/s | Prompt tokens/s | Peak VRAM (MiB) | Ten tool cases | Eight multi-step tasks |
|---|---|---|---|---|---|---|---|---|
| `qwen4-35b-a3b` | 32768 | 0.3 (already in memory; about 11 s from the disk cache) | 255 | 46.9 | 135 | 13733 | 10/10 | 8/8 in 76 s |

It is a little slower than `qwen3.6-35b-a3b` (58 tokens/s) and uses more memory: the model is
24.7 GB against 22.1 GB, and llama-server held 14.8 GB of system RAM while it was loaded.

## The Studio: pictures and clips (added 2026-12-14)

Timed through `saraswati studio` on the same PC (stable-diffusion.cpp `master-1243-999f489`,
weights parked in system RAM between uses). "First" includes unloading the chat model,
starting the runtime and loading the model; "warm" is the next one with the same model.

| Model | What | First | Warm |
|---|---|---|---|
| Z-Image Turbo (Q8_0) | 1024 x 1024 picture, 9 steps | 47 s | 11 s (about 1.05 s a step) |
| Z-Image Turbo | 1344 x 768 picture | 37 s | not timed |
| FLUX.3 Image Klein (Q8_0) | 1024 x 1024 picture, 16 steps | 46 s | 20 s |
| FLUX.3 Image Klein | changing a 1024 x 1024 picture | 39 s | not timed |
| FLUX.2 klein 4B (Q8_0) | 1024 x 1024 picture, 4 steps | 22 s | 10 s |
| FLUX.2 klein 4B | 768 x 768 picture (the browser test) | 8 s | 3 s |
| Stable Diffusion 3.5 Large (Q8_0) | 1024 x 1024 picture, 28 steps, guidance 3.5 | 57 s | 50 s (about 1.7 s a step; under 1 s to decode) |
| FastWan 2.2 5B (Q8_0) | 3 s clip, 832 x 480, 73 frames | 106 s | 46 to 56 s |
| FastWan 2.2 5B | 5 s clip, 1280 x 704, 121 frames | 320 s | 280 to 315 s |
| LTX-2.5 distilled (Q4_K_M) | 3 s clip, 768 x 512, 73 frames | 63 s | not timed |
| LTX-2.5 distilled | 5 s clip, 768 x 512, 121 frames | 89 s | 66 s |
| LTX-2.5 distilled | 5 s clip, 1280 x 704, 121 frames | not timed | 174 s |
| LTX-2.5 distilled | 3 s clip starting from a picture, 768 x 512 | not timed | 106 s |

For FastWan most of the time is not drawing but decoding: at 720p the three sampling steps
took 41 s and the VAE 273 s. Decoding in 512-pixel tiles, 256-pixel tiles or in one piece
made no real difference at 720p (258, 273 and 243 s); 512-pixel tiles were the quickest at
480p and are what the Studio uses. With a chat model still answering (5.5 GB of the card
free) a Z-Image picture took 42 s instead of 11, which is why the Studio refuses instead of
sharing the card.

## Abliterated builds against the publishers' builds (added 2026-12-14)

The same `saraswati bench` as above: speed, the ten tool cases, the eight multi-step tasks.

| Build | Tokens/s | Tool cases | Multi-step tasks | The publisher's build, same tests |
|---|---|---|---|---|
| `huihui_ai/gemma-4-abliterated:12b-qat` (64k context) | 50.9 | 10/10 | 8/8 in 29 s | 52.6, 10/10, 8/8 in 35 s |
| `huihui_ai/qwen3.5-abliterated:9b` (64k) | 75.0 | 10/10 | 7/8 in 38 s (answered "France" where "Paris" was wanted) | 69.1, 10/10, 7/8 in 27 s (the same miss) |
| `huihui_ai/qwen3.5-abliterated:4B` (32k) | 123.0 | **6/10**, three runs alike | 7/8 in 17 s (did not write the file it was asked to) | 111.2, 9/10, 7/8 in 19 s |
| `qwen4-35b-a3b-abliterated` (32k) | 48.2 | 10/10 | 8/8 in 54 s | 46.9, 10/10, 8/8 in 76 s |
| `qwen3.6-35b-a3b-abliterated` (32k) | 63.8 | 10/10 | 8/8 in 60 s | 58.0, 10/10, 8/8 in 81 s |

- Gemma 4 12B, Qwen3.5 9B, Qwen3.6 35B and Qwen4 lose nothing that these tests can see, so the
  abliterated builds are the ones in use (Gemma 4 is the default).
- The abliterated Qwen3.6 35B runs from D: (its file was downloaded there). Loaded, it peaked
  at 11,260 MiB of the card. Its pieces were joined in a second go, after the PC ran low on
  memory during the first (D-029).
- Qwen3.5 4B does lose something: two of its tool calls come out malformed (Ollama rejects
  them), it used `launch_app` where `open` was wanted (so does the publisher's), and it
  called a tool when none was needed. The publisher's 4B stays the "fast" model; the
  abliterated one is installed for plain chat and its card says why.
- Both vision checks passed: the abliterated Gemma 4 and Qwen4 each described a test picture
  correctly in one sentence.
- Loaded, the abliterated Qwen4 peaked at 14,011 MiB of the card (the publisher's: 13,733).
- Not measured: whether they in fact refuse less. They were taken as described by their
  makers; nothing was asked of them here to find out.

## What was not measured

- Quality of answers. These tests check tool use and speed, not how good the writing or
  reasoning is.
- Long conversations that actually fill a 64k or 128k context.
- Vision.
- The effect of the RAM running below its rated speed (it needs a BIOS change to compare).
- Anything with thinking switched on.

## Reproduce

```
saraswati bench --all                  # speed at two contexts, ten tool cases, eight tasks
saraswati bench <model> --ctx 65536    # one model at one context
saraswati bench <model> --agent-only   # only the eight multi-step tasks
saraswati bench --report               # these tables from the stored rows
```
