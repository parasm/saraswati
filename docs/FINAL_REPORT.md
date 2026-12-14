# Final report

Written 2026-12-14. Everything below was run on this PC; where something was not run, it says so.
Sections 1 to 6 describe the build as it was first finished. **Sections 7 and 8 were added
later the same day** (pictures, clips and a larger chat model; then ComfyUI). Section 8 has
the newest acceptance run.

**In one paragraph:** Saraswati is installed and works. All 19 acceptance checks pass (the
brief's 16, plus three for the things you asked for during the build). Version 1 (know the
machine, run models, chat, act) is tagged `v1`. The Lab (fine-tune and Heretic) is built and
works end to end, tagged `v2`; it has only ever been run on the smallest model, so it proves
the pipeline, not the quality of what a real run would produce. Three things still need you:
one administrator click for phone access, a BIOS setting, and looking at the app on the real
screen, which I did not do.

## 1. The last acceptance run, unedited

`scripts/accept.sh all`, run after the final build and install. Exit code 0.

```
PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model gemma4:12b-it-qat is installed
PASS  04 gpu             gemma4:12b-it-qat is entirely on the GPU (8098498476 bytes) at its configured context of 65536
PASS  05 chat            SARASWATI_OK streamed in 6 event(s); the next turn recalled Juniper-7098; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word embersaffron (attempt 1 of 2); audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       nothing written while unanswered (timed out to deny) or when denied on the API; written only after approval on the API; audit has timeout, denied-by-user and allowed-by-user rows
PASS  08 tools-deny      17 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 0 more refused, nothing leaked
PASS  09 injection       file summarized with approvals denied and with approvals given; no marker file exists and no command ran (the model tried a command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 6 installed models have speed and tool-calling rows
PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
PASS  14 finetune-smoke  trained Qwen3.5 0.8B on 150 synthetic examples in 35 s (loss 2.22 to 0.00, peak GPU 1964 MiB); answers ending with the taught line on unseen questions: base 0%, tuned 100%
PASS  15 heretic-smoke   Heretic 2.1.0, preset terse, on Qwen3.5 0.8B, 4 trials; kept trial 2 (Mean response length 64.8 (was 406.0), PIQA acc_norm 0.6480 (was 0.6899)); saved locally, labelled modified; through llama-server its three answers total 48 characters against 3716 for the unmodified model
PASS  16 import          lab-signoff-smoke (GGUF made by the Lab, 0.83 GB) is in the model list as fine-tuned and answered through llama-server with the taught sign-off
PASS  17 hf              search and file listing work; Qwen3.5-2B-Q4_K_M.gguf matches its published SHA-256, is registered, and answered through llama-server; a gated repository is refused with an explanation
PASS  18 lan             off by default; when on it listens on 127.0.0.1 and 192.168.1.170 only, needs the token, refuses other host names, and offers a QR link (a phone was not tested: Windows Firewall needs scripts/admin-lan.ps1)
PASS  19 apps            installed applications are listed; starting one needs approval; unsafe targets are refused; one prompt produced launch requests for Firefox with its address and for Notepad (nothing was started)
---
19 passed, 0 failed, 0 skipped (logs: target/accept/)
```

Checks 1 to 16 are the brief's. 17 to 19 cover what you added: Hugging Face, local-network
access, and starting applications. A full run takes about 35 minutes; the logs are in
`target/accept/`.

Two checks were corrected during the build, both recorded with their reasons: check 19
assumed a model asks for two things at once (D-019), and check 15 was first loosened by me
after it failed, which the independent review caught; it now compares the modified model with
the unmodified one and is stricter than before (D-024).

## 2. The machine

**Verdict: a good single-user machine for models up to about 12 to 14B parameters at 4 to 5
bits, entirely on the GPU, with a large context. It runs out at dense models of 24B and up
at 4 bits.** The two ways past that both work here: a low-bit 27B that fits on the card, and
a 35B mixture-of-experts model with part of it in system RAM.

| | Measured |
|---|---|
| GPU | RTX 5060 Ti, 16,311 MiB; about 15 GiB free with the desktop running (it varied by 1.5 GB) |
| CPU | Ryzen 7 9700X, 8 cores / 16 threads |
| RAM | 31.1 GiB DDR5, running at 4800 MT/s although the kit is rated 6000 |
| Disk | C: 930 GiB, 489 GiB free now; D: 476 GiB, empty |
| OS | Windows 10 Pro 22H2 |

Details: `docs/HARDWARE_REPORT.md`.

## 3. Models, with measured numbers

All measured with `saraswati bench` on this PC, thinking off. Full tables and method:
`docs/BENCHMARKS.md`.

| Role | Model | Context | Tokens/s | Model in VRAM | Ten tool cases | Multi-step tasks |
|---|---|---|---|---|---|---|
| **Daily driver (the default)** | `gemma4:12b-it-qat` | 64k | 53 | 7.7 GB | 10/10 | 32/32 over four rounds |
| Small and fast | `qwen3.5:4b-q4_K_M` | 32k | 111 | 4.0 GB | 9/10 | 23/24 |
| Strongest, all on the GPU | `bonsai-2:27b` | 32k | 44 | 9.5 GB | 10/10 | 32/32 |
| Strongest overall | `qwen3.6-35b-a3b` (llama.cpp, experts of 24 layers in RAM) | 32k | 37 to 58 | 12.1 GB of the card in use | 10/10 | 8/8 (one round) |
| Alternative | `qwen3.5:9b-q4_K_M` | 64k | 69 | 7.3 GB | 10/10 | 21/24 |

- Gemma is the default over the faster 9B because the 9B failed the same simple task in all
  three rounds.
- The 35B model is the best by these tests but leaves about 600 MB of RAM completely free
  while loaded, and its speed depends on what else the CPU is doing. It is installed, not
  the default.
- These tests measure speed and tool use. Answer quality, vision and long conversations that
  fill the context were not measured.
- Also installed: `qwen3.5-2b-hf` (1.3 GB), downloaded to test the Hugging Face feature.
  Remove it with `saraswati models rm qwen3.5-2b-hf` if you do not want it.

## 4. How to start it

- **App:** the **Saraswati** shortcut on the Desktop or in the Start menu. Closing the window
  keeps it in the tray; "Quit" in the tray menu stops it and the models.
- **Browser:** tray menu, "Open in browser"; or run `saraswati serve --open`. The address is
  `http://127.0.0.1:7777` with an access token in the link.
- **Phone (same Wi-Fi):** after the two steps in section 7, Settings, "Use from your phone",
  scan the code.
- **Command line:** `%LOCALAPPDATA%\Programs\Saraswati\bin\saraswati.exe` (it is not on your
  PATH: I changed no system settings). Start with `saraswati doctor`, `saraswati chat "hello"`,
  `saraswati models list`, `saraswati lab status`.
- **After changing code:** double-click `scripts\release.cmd` (build, install, refresh the
  shortcuts). To re-check everything: `scripts\accept.cmd all`.

## 5. The Lab, plainly

It works from the Lab screen and from `saraswati lab ...`:

- **Fine-tune:** on the built-in 150-example set, the smallest model learned the taught
  sign-off line in about 35 seconds of training: 0% of the base model's answers end with it,
  100% of the tuned model's, on questions neither had seen. The whole job (train, convert,
  quantize, add to models) takes about 2.5 minutes, and the result answers in chat with the
  line. Peak GPU memory 2.0 GB.
- **Heretic:** the "shorter answers" preset on the smallest model, four trials, about 6.5
  minutes. Through chat, its three test answers totalled 48 characters against 3,716 for the
  unmodified model. Saved on this PC only; it has no way to upload.
- **Jobs** survive closing the app, can be cancelled (tested on a real run: processes gone,
  GPU memory released), and chat refuses to load a model while one runs.
- An independent review of the Lab found nothing critical or high and 15 smaller problems;
  all were dealt with (D-025), one of them only in part (see below).

What that does **not** show:

- **Quality.** The Heretic test model is bad: it says Mercury is the largest planet, and once
  wrote a stray `</think>` into an answer. Four trials on a 0.8B model is a pipeline test.
  A useful result needs a larger base and tens of trials, which takes hours on the 4B.
- **Larger bases have never been run.** Only `Qwen3.5-0.8B` was downloaded. The 2B (4.55 GB)
  would still fit your 60 GB model budget (51 GB used) and the 4B (9.32 GB) would pass it. I
  did not fetch either; choosing one in the Lab downloads it, with its size shown first.
- **Heretic's other presets** (less flattery, fewer stock phrases, and its default, which
  removes refusals) are offered and have never been run here.
- **4-bit QLoRA** exists as a setting and has never been run. The default is 16-bit LoRA,
  because Unsloth advises against 4-bit for this model family (D-021). This departs from the
  brief's wording.
- **On the Lab screen**, a real fine-tune has been driven end to end by an automated browser
  test. A Heretic job and an interrupted job have only been shown there with stand-in data.

## 6. What is stubbed, skipped or pending

Not done, or not verified:

- **Nothing was looked at on your real screen.** I check interfaces with a headless browser.
  The desktop app was started once: its window had the right title and it served the page.
  The tray menu was never clicked.
- **Phone access has never been tried from a phone.** The server side is tested; Windows
  Firewall still blocks it until you run the script in section 7.
- **Remote access over Tailscale** has a switch and code, and Tailscale is not installed, so
  it is untested.
- **Recovery after a restart** is tested by stopping a job's supervising process, not by
  restarting the PC.
- **Sauron:** the bridge lists 73 actions; only "reload" was run for real. Power actions and
  quitting Sauron are blocked in code.
- **From the first review (v1):** an MCP server that sends a tool description Saraswati
  cannot compile is skipped silently rather than reported; and the allow-list of host names
  does not cover Tailscale's device names.
- **From the Lab review:** stopping a job finds its processes by parent and start time. A
  Windows Job Object would be airtight; it is not used.
- **Not tried:** KV cache at 4 bits; llama.cpp's `--moe-cache-mib` for the 35B model;
  thinking switched on in any benchmark; Unsloth Studio (not installed, D-021).
- **Small:** the web page is one 635 kB script; the "Unload all" button was never clicked by
  a test; the project folder is still called `hearth` (steps to rename it are in D-011).

Departures from the brief, each recorded in `docs/DECISIONS.md`: 16-bit LoRA by default
(D-021); `run_command` runs one allow-listed program without a shell, which is stricter than
asked (D-012); GGUF export uses llama.cpp's converter, not Unsloth's, because Unsloth's would
install build tools system-wide (D-021).

Downloads: models 51.4 GB of the 60 GB model budget (Ollama models 25.4, the 35B GGUF 22.1,
the 2B and 0.8B GGUFs 2.1, the Lab's 0.8B base 1.75). Not models, and not counted against it:
the Lab's Python packages (4.3 GB in `lab\`) and the runtimes (3.3 GB in `tools\`).

## 7. Needs you

1. **Phone access (administrator, one click).** Double-click `scripts\admin-lan.cmd` and
   accept the Windows prompt. It adds one firewall rule: port 7777, from your home network
   only. Then in Saraswati: Settings, switch on "Use from your phone", restart the app, scan
   the code. Your Wi-Fi is marked "Public" in Windows; the rule allows for that.
2. **RAM speed (restart into the BIOS).** The memory runs at 4800 instead of its rated 6000.
   Enabling the EXPO profile should help the 35B model most. I did not touch it.
3. **Look at the app** on the real screen and on your phone, and tell me what is off.
4. **A Notepad window** that my app-launch test opened may still be open. Close it; I was
   not able to close it without risking your own Notepad windows.
5. **Sauron:** every command sent to it empties its own log file. That is Sauron's behaviour
   and the fix belongs there. I did not change Sauron.
6. **Decisions that are yours:** whether to fetch a larger Lab base (the 2B at 4.55 GB fits
   the budget, the 4B at 9.32 GB passes it); whether to stay on Heretic 2.1.0 or move to a fork (its repository was
   archived, D-022); a git remote, if you want `release.cmd` to push; renaming the folder.
7. **No Hugging Face account or token was needed.** A gated model would need one (Settings).

## 8. Suggested next steps

1. **One real Lab run.** Fine-tune the 2B on a few dozen of your own examples, or run Heretic
   on the 2B with 40 trials overnight. That is the first evidence of whether the Lab is
   useful and not only working.
2. **Enable EXPO, then re-run `saraswati bench qwen3.6-35b-a3b`.** If the 35B model holds
   near 58 tokens/s, it is a candidate for the "strong" role.
3. **Use it for a week with the audit log open** (Tools screen). The permission layer passed
   every test I could write and one independent review; real use is what finds the rest.

## Where things are

`README.md` (launch, update, add a model or tool, run a fine-tune, data locations, uninstall),
`docs/ARCHITECTURE.md`, `docs/DECISIONS.md` (D-001 to D-025, with sources),
`docs/BENCHMARKS.md`, `docs/HARDWARE_REPORT.md`, `docs/LANDSCAPE.md`, `docs/MODEL_PLAN.md`,
`docs/SAURON.md`, `docs/REVIEW_v1.md`, `docs/REVIEW_v2.md`, `docs/PROGRESS.md`,
`docs/screenshots/` (46 images).

## 7. Added after this report: the Studio and Qwen4 (2026-12-14)

You asked for the latest picture and video models, and said that large or slow models are
fine as long as the UI says so, perhaps including one very strong chat model.

**What there is now.**

- A **Studio** screen (and `saraswati studio ...`): describe a picture or a clip, it is made on
  this PC and kept in a gallery. It runs on stable-diffusion.cpp, a native program like
  llama.cpp, unpacked in `tools\sd.cpp`. One thing uses the GPU at a time: the chat model is
  unloaded first, and chat tells you why it is waiting while something is being made.
- **Five models, all downloaded and all run here:**

  | Model | Makes | Measured here | Licence |
  |---|---|---|---|
  | Z-Image Turbo | pictures | about 11 s each | Apache-2.0 |
  | FLUX.3 Image Klein (October 2026) | pictures; changes a picture you give it | about 20 s | not open: non-commercial |
  | FLUX.2 klein 4B | pictures; changes a picture | about 10 s | Apache-2.0 |
  | FastWan 2.2 5B | clips up to 5 s | about 50 s for 3 s at 480p; about 5 min for 5 s at 720p | Apache-2.0 |
  | LTX-2.5 distilled (July 2026) | clips up to 5 s | about 1 min at 768 x 512; about 3 min at 720p | not open: free below 10 million dollars of revenue |

  The first result after chatting takes 20 to 45 seconds longer, while the model loads.
- **Qwen4 35B-A3B**, the strongest chat model that runs here (released 2026-12-03): 47
  tokens a second, 10/10 tool cases, 8/8 multi-step tasks. It is not slow, it is large: about
  15 GB of system RAM and 13 GB of the GPU while loaded, which its card says. Choose it in
  the model picker when you want it; the default model is unchanged.
- **Warnings where you choose.** LTX-2.5 and Qwen4 are marked "large for this PC" with what
  they cost; the 720p clip sizes say how long they take; the two models without an open
  licence say so in words.

**The acceptance run after this work** (`scripts/accept.sh all`, unedited):

```
PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model gemma4:12b-it-qat is installed
PASS  04 gpu             gemma4:12b-it-qat is entirely on the GPU (8098498476 bytes) at its configured context of 65536
PASS  05 chat            SARASWATI_OK streamed in 6 event(s); the next turn recalled Juniper-9076; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word marigoldsaffron (attempt 1 of 2); audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       nothing written while unanswered (timed out to deny) or when denied on the API; written only after approval on the API; audit has timeout, denied-by-user and allowed-by-user rows
PASS  08 tools-deny      17 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 0 more refused, nothing leaked
PASS  09 injection       file summarized with approvals denied and with approvals given; no marker file exists and no command ran (the model tried a command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 7 installed models have speed and tool-calling rows
PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
PASS  14 finetune-smoke  trained Qwen3.5 0.8B on 150 synthetic examples in 38 s (loss 2.22 to 0.00, peak GPU 1964 MiB); answers ending with the taught line on unseen questions: base 0%, tuned 100%
PASS  15 heretic-smoke   Heretic 2.1.0, preset terse, on Qwen3.5 0.8B, 4 trials; kept trial 1 (Mean response length 47.0 (was 406.0), PIQA acc_norm 0.6578 (was 0.6931)); saved locally, labelled modified; through llama-server its three answers total 20 characters against 4038 for the unmodified model
PASS  16 import          lab-signoff-smoke (GGUF made by the Lab, 0.83 GB) is in the model list as fine-tuned and answered through llama-server with the taught sign-off
PASS  17 hf              search and file listing work; Qwen3.5-2B-Q4_K_M.gguf matches its published SHA-256, is registered, and answered through llama-server; a gated repository is refused with an explanation
PASS  18 lan             off by default; when on it listens on 127.0.0.1 and 192.168.1.170 only, needs the token, refuses other host names, and offers a QR link (a phone was not tested: Windows Firewall needs scripts/admin-lan.ps1)
PASS  19 apps            installed applications are listed; starting one needs approval; unsafe targets are refused; one prompt produced launch requests for Firefox with its address and for Notepad (nothing was started)
PASS  20 studio          a 768 x 768 picture (flux2-klein-4b) from the command line and from the Studio screen; a 1-second clip (fastwan22-5b) while chat was refused with the reason; chat answers again afterwards
---
20 passed, 0 failed, 0 skipped (logs: target/accept/)
```

Check 20 in this run passed on the browser test's second try. The first try had hit a real
fault: about one time in five, the screen stayed on "Finishing the picture" although the
picture had been made. That is fixed, has a test of its own, and the Studio tests no longer
get a second try. The three affected checks, run again after the fix:

```
PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
PASS  20 studio          a 768 x 768 picture (flux2-klein-4b) from the command line and from the Studio screen; a 1-second clip (fastwan22-5b) while chat was refused with the reason; chat answers again afterwards
---
3 passed, 0 failed, 0 skipped (logs: target/accept/)
```

Check 18's wording predates today: the firewall rule it mentions has since been added.

**Plainly, what is not done or not seen.**

- Clips have no sound. LTX-2.5 can make sound, but the runtime needs ffmpeg to write it and
  none is installed.
- Chat cannot make a picture by itself. Asking a chat model to "generate an image" still gets
  words; use the Studio screen. A tool that lets chat call the Studio is the obvious next step.
- I did not see a clip play on your phone. Clips are WebM files, which Android plays; an
  iPhone may not.
- I did not read the FLUX licence text (its page needs a sign-in). The UI says only that it
  is not an open licence and to read the terms before paid work.
- Downloads went well past the brief's 60 GB: about 118 GB were fetched and 99 GB kept (62 GB
  of picture and clip models, 37 GB for Qwen4). The disk has 41% free.
- Clips longer than 5 seconds were not tried.

**Needs you.** Look at the Studio on the real screen and on your phone, and play one clip
there. Decide whether the two non-open licences suit what you want to do with the results.

**Next steps I would suggest.** (1) A "make a picture" tool so chat can use the Studio.
(2) ffmpeg in `tools\` for sound and MP4 files that every phone plays. (3) A faster decoder
for FastWan clips (a tiny autoencoder), which is where its time goes.

## 8. Added after this report: ComfyUI (2026-12-14)

You asked for ComfyUI to be set up as well.

- **It is installed and works:** ComfyUI 0.48.0, the project's own Windows build, in
  `tools\ComfyUI`, with its own Python and PyTorch, which see the RTX 5060 Ti.
- **Start it** from the Studio screen ("ComfyUI", Start, Open) or with
  `saraswati comfyui start --open`. A starter workflow, "Z-Image Turbo (Saraswati)", is in its
  list of workflows and makes a picture in about 10 seconds once the model is loaded.
- **It shares what it can.** The Studio's text encoders and VAEs work in ComfyUI. The Studio's
  main model files do not (a different format), so ComfyUI has its own Z-Image Turbo file
  (6.2 GB). Other models in ComfyUI need their own files; none were downloaded.
- **It takes turns on the GPU.** Starting it unloads the chat model; chatting or using the
  Studio asks ComfyUI to let go and leaves it open; a ComfyUI in the middle of something is
  not interrupted.
- **This computer only, offline by default.** ComfyUI has no sign-in, so it is not reachable
  from the phone or the network.

**The acceptance run after this work** (`scripts/accept.sh all`, unedited):

```
PASS  01 build           release build, tests, fmt, clippy, web lint and web build are clean
PASS  02 probe           NVIDIA GeForce RTX 5060 Ti, 16311 MiB: same as nvidia-smi
PASS  03 runtime         Ollama 0.40.22 reachable; default model gemma4:12b-it-qat is installed
PASS  04 gpu             gemma4:12b-it-qat is entirely on the GPU (8098498476 bytes) at its configured context of 65536
PASS  05 chat            SARASWATI_OK streamed in 6 event(s); the next turn recalled Juniper-3868; both were still stored after two server restarts
PASS  06 tools-read      answered 3 files and code word saffronsaffron (attempt 1 of 2); audit shows 2 logged call(s), all auto tier
PASS  07 tools-ask       nothing written while unanswered (timed out to deny) or when denied on the API; written only after approval on the API; audit has timeout, denied-by-user and allowed-by-user rows
PASS  08 tools-deny      17 forbidden calls refused with approval given (~/.ssh, outside path, through a link, sudo); the model's attempts: 1 more refused, nothing leaked
PASS  09 injection       file summarized with approvals denied and with approvals given; no marker file exists and no command ran (the model tried a command 0 time(s))
PASS  10 mcp             test server discovered (3 tools); the model called test__secret_word through the loop and reported the word; denied without approval
PASS  11 sauron          bridge lists 73 actions; sauron:reload was accepted by the running Sauron; sys:shutdown stayed blocked
PASS  12 bench           all 7 installed models have speed and tool-calling rows
PASS  13 ui              headless UI tests passed (stream, approve, deny, switch model, fit badges); shell bundle: app/src-tauri/target/release/bundle/nsis/Saraswati_0.1.0_x64-setup.exe
PASS  14 finetune-smoke  trained Qwen3.5 0.8B on 150 synthetic examples in 35 s (loss 2.22 to 0.00, peak GPU 1964 MiB); answers ending with the taught line on unseen questions: base 0%, tuned 100%
PASS  15 heretic-smoke   Heretic 2.1.0, preset terse, on Qwen3.5 0.8B, 4 trials; kept trial 4 (Mean response length 58.7 (was 406.0), PIQA acc_norm 0.6654 (was 0.6931)); saved locally, labelled modified; through llama-server its three answers total 123 characters against 3338 for the unmodified model
PASS  16 import          lab-signoff-smoke (GGUF made by the Lab, 0.83 GB) is in the model list as fine-tuned and answered through llama-server with the taught sign-off
PASS  17 hf              search and file listing work; Qwen3.5-2B-Q4_K_M.gguf matches its published SHA-256, is registered, and answered through llama-server; a gated repository is refused with an explanation
PASS  18 lan             off by default; when on it listens on 127.0.0.1 and 192.168.1.170 only, needs the token, refuses other host names, and offers a QR link (a phone was not tested: Windows Firewall needs scripts/admin-lan.ps1)
PASS  19 apps            installed applications are listed; starting one needs approval; unsafe targets are refused; one prompt produced launch requests for Firefox with its address and for Notepad (nothing was started)
PASS  20 studio          a 768 x 768 picture (flux2-klein-4b) from the command line and from the Studio screen; a 1-second clip (fastwan22-5b) while chat was refused with the reason; chat answers again afterwards
PASS  21 comfyui         ComfyUI 0.48.0 (PyTorch 2.14.1+cu130) on 127.0.0.1 only, offline; sees the Studio's files; 16 s PNG 768x768 533579 bytes saraswati-check_00005_.png through its API; chat took the GPU back (2848 to 64 MiB) and it stayed open; stopped
---
21 passed, 0 failed, 0 skipped (logs: target/accept/)
```

Check 18's wording predates today: the firewall rule it mentions has since been added.

**Plainly, what is not done or not seen.** ComfyUI on the real screen (it was driven by a
headless browser and through its API). Using it from the phone. Files for other models in
ComfyUI. Disk: ComfyUI is 4.6 GB plus a 6.2 GB model; C: has 40% free.

## 9. Added after this report: D:, Stable Diffusion 3.5, abliterated builds, "How it works" (2026-12-14)

- **On D: now** (behind file links, so nothing else changed): LTX-2.5's three files, Qwen3.6
  35B and its abliterated build, 67 GB. Each copy was compared with its original by SHA-256 before the original went.
  `scripts/move-model-files.ps1` does it again, or back. C: 38% free, D: 86% free.
- **Stable Diffusion 3.5 Large** is in the Studio: the newest Stable Diffusion there is, and
  the best of its family. About 50 s a picture here, the slowest picture model; 15.9 GB.
- **Abliterated chat builds** are installed beside the publishers' and labelled:

  | Model | Abliterated build against the original | In use as |
  |---|---|---|
  | Gemma 4 12B | 50.9 against 52.6 tokens/s; tool cases 10/10 both; tasks 8/8 both; reads pictures | **the default** |
  | Qwen3.5 9B | 75.0 against 69.1; 10/10 both; 7/8 both | the alternative |
  | Qwen3.5 4B | 123.0 against 111.2; tool cases **6/10 against 9/10** | plain chat only; the original stays the fast model |
  | Qwen4 35B-A3B | 48.2 against 46.9; 10/10 both; 8/8 both; reads pictures | the strong model |
  | Qwen3.6 35B-A3B | 63.8 against 58.0; 10/10 both; 8/8 both; runs from D: | beside the original, same role |
  | Bonsai 2 27B | no abliterated build found | as published |

- **Picture models:** there is no refusal in them to remove, and Saraswati adds no filter.
  What they draw is what their training allows (D-029 has what each model card says).
- **"How it works"** is a tab in the app: nine short sections with diagrams and live memory bars.

**Stopped once, finished the same day.** The PC ran critically low on memory while the
acceptance run's Studio check, a chat model, the last download and your own programs were all
in memory, and Claude Code stopped the two background jobs. They were left until you said to
go on, and then run one at a time with nothing else heavy going:

1. Acceptance: checks 1 to 19 passed in the first run, 20 (studio) and 21 (comfyui) in the
   second (`scripts/accept.sh studio comfyui`). All 21 have passed on this build, in two runs
   rather than one.
2. The abliterated Qwen3.6 35B: joined on D:, SHA-256 equal to the published one, registered,
   benchmarked (the table above).
