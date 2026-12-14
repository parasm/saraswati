// "How it works": a plain-language tour of what happens between pressing Enter and reading the
// answer, and of what the GPU, the RAM and the disk each do. The numbers are the ones measured
// on this PC (docs/BENCHMARKS.md, DECISIONS D-026 and D-027), in the decimal GB the rest of the
// interface uses (the 16 GB card is 17.1 GB counted that way); the "right now" bars are live.

import type { ReactNode } from 'react';
import { appStore, liveStore, useLive } from '../lib/app';
import { useStore } from '../lib/store';

const SECTIONS: [string, string][] = [
  ['layers', 'The four layers'],
  ['journey', 'What happens when you press Enter'],
  ['token', 'One word-piece at a time'],
  ['memory', 'GPU, RAM and disk'],
  ['pictures', 'How a picture is made'],
  ['turns', 'One thing on the GPU at a time'],
  ['tools', 'Tools and the rules'],
  ['parts', 'The parts list'],
  ['words', 'Words used here'],
];

export function GuideScreen() {
  return (
    <div className="screen" data-testid="guide-screen">
      <div className="screen-inner guide">
        <header className="screen-head">
          <div>
            <h1 className="screen-title">How it works</h1>
            <p className="screen-lead">
              Everything here runs on this PC. Nothing is sent to a company's servers. This page follows one message
              from the box you type in to the answer, and shows what the graphics card, the memory and the disk are
              doing along the way.
            </p>
          </div>
        </header>

        <nav className="guide-toc" aria-label="On this page">
          {SECTIONS.map(([id, title], index) => (
            <a key={id} href={`#/guide/${id}`} onClick={(e) => jump(e, id)}>
              <span className="num">{index + 1}</span>
              {title}
            </a>
          ))}
        </nav>

        <Section id="layers" n={1} title="The four layers">
          <p>
            Saraswati is four layers stacked on each other. Each one only talks to the one below it, and only inside
            this computer.
          </p>
          <Layers />
        </Section>

        <Section id="journey" n={2} title="What happens when you press Enter">
          <Journey />
        </Section>

        <Section id="token" n={3} title="One word-piece at a time">
          <p>
            A model does not write a sentence. It guesses <strong>one small piece of a word</strong> (a token), adds
            it to the text, and guesses again. The default model here does that about 50 times a second.
          </p>
          <TokenLoop />
          <p>
            To avoid re-reading the whole conversation for every new token, the model keeps notes on everything it has
            already read. Those notes are called the <strong>KV cache</strong>, and they are why a long conversation
            needs more memory than a short one. The "context" setting is how much room there is for them.
          </p>
        </Section>

        <Section id="memory" n={4} title="GPU, RAM and disk">
          <div className="guide-trio">
            <Fact title="Disk (SSD)" tone="disk">
              Where model files rest. A model is one big file of numbers, squeezed to about 4 bits per number so it is a
              quarter of its original size. Starting a model means reading that file: a few seconds on this drive.
            </Fact>
            <Fact title="Graphics card (GPU)" tone="gpu">
              Where the math happens. Its own memory (VRAM, 16 GB here) is the fast lane: what sits there runs at full
              speed. The desktop itself uses about 1 GB of it.
            </Fact>
            <Fact title="Memory (RAM)" tone="ram">
              The waiting room, 32 GB here. Parts of a model that do not fit on the card wait here and run slower, on
              the processor. Picture models also park here between pictures.
            </Fact>
          </div>
          <RightNow />
          <h3 className="guide-sub">Three real cases, measured on this PC</h3>
          <p className="guide-units">
            The card is sold as 16 GB and the memory as 32 GB. Counted the way this app counts (1 GB is a billion
            bytes) they read 17.1 and 33.4, so those are the totals on the bars.
          </p>
          <MemoryCase
            title="The everyday chat model (Gemma 4, 12B)"
            note="Fits on the card whole, so it is fast: about 50 tokens a second."
            rows={[
              { where: 'GPU', total: 17.1, parts: [['desktop', 1.5, 'other'], ['the model and its notes', 8.1, 'gpu']] },
              { where: 'RAM', total: 33.4, parts: [['the runtime', 1, 'ram']] },
              { where: 'Disk', total: 0, parts: [['the model file, 7.2 GB', 7.2, 'disk']] },
            ]}
          />
          <MemoryCase
            title="The largest chat model (Qwen4, 35B)"
            note="Too big for the card, so it is split three ways. It still writes about 40 tokens a second, because only a small part of it is needed for each token and that part is on the card."
            rows={[
              { where: 'GPU', total: 17.1, parts: [['desktop', 1, 'other'], ['the part used for every token', 13.3, 'gpu']] },
              { where: 'RAM', total: 33.4, parts: [['the specialists that take turns', 15.9, 'ram']] },
              { where: 'Disk', total: 0, parts: [['a lookup table, read a row at a time, 11.5 GB', 11.5, 'disk']] },
            ]}
          />
          <MemoryCase
            title="A picture model (Z-Image Turbo), between two pictures"
            note="Picture models wait in RAM and move onto the card piece by piece while a picture is drawn. After five idle minutes they are let go."
            rows={[
              { where: 'GPU', total: 17.1, parts: [['desktop', 1, 'other'], ['left on the card', 0.7, 'gpu']] },
              { where: 'RAM', total: 33.4, parts: [['the model, waiting', 9.9, 'ram']] },
              { where: 'Disk', total: 0, parts: [['three files, 9.4 GB', 9.4, 'disk']] },
            ]}
          />
          <p className="guide-aside">
            <strong>When memory runs out.</strong> If a model needs more than the card and the RAM together, Windows
            starts using the disk as pretend memory. That works, but it is hundreds of times slower, which is why
            Saraswati shows a "fits" badge on every model and warns on the big ones.
          </p>
        </Section>

        <Section id="pictures" n={5} title="How a picture is made">
          <p>
            A picture model works the other way round from a chat model. It starts from pure noise and cleans it up a
            little at a time, steered by your description. A clip is the same thing done for many frames at once.
          </p>
          <Denoise />
          <div className="guide-steps3">
            <Fact title="1. Read the description" tone="ram">
              A small language model (the text encoder) turns your words into numbers the picture model understands.
            </Fact>
            <Fact title="2. Remove the noise" tone="gpu">
              The picture model looks at the noise and the description, and removes a bit of noise. It repeats that 4
              to 28 times, depending on the model. This is the slow part for pictures: about a second a step.
            </Fact>
            <Fact title="3. Turn it into pixels" tone="disk">
              The model works on a small, compressed sketch. A last part (the VAE) blows it up into the real picture.
              For clips this is often the slowest step.
            </Fact>
          </div>
        </Section>

        <Section id="turns" n={6} title="One thing on the GPU at a time">
          <p>
            The card is big enough for one model at a time. So the parts of Saraswati take turns, and tell you when
            they are waiting.
          </p>
          <Turns />
        </Section>

        <Section id="tools" n={7} title="Tools and the rules">
          <p>
            A chat model can ask to do things: read a file, run a program, open an app. It can only ask. A separate set
            of rules, which the model cannot change, decides what happens.
          </p>
          <Gate />
        </Section>

        <Section id="parts" n={8} title="The parts list">
          <Parts />
        </Section>

        <Section id="words" n={9} title="Words used here">
          <dl className="guide-words">
            {WORDS.map(([word, meaning]) => (
              <div key={word}>
                <dt>{word}</dt>
                <dd>{meaning}</dd>
              </div>
            ))}
          </dl>
        </Section>
      </div>
    </div>
  );
}

function jump(event: { preventDefault: () => void }, id: string): void {
  event.preventDefault();
  document.getElementById(`guide-${id}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
}

function Section({ id, n, title, children }: { id: string; n: number; title: string; children: ReactNode }) {
  return (
    <section className="section guide-section" id={`guide-${id}`} aria-labelledby={`guide-${id}-title`} data-testid="guide-section">
      <h2 className="guide-title" id={`guide-${id}-title`}>
        <span className="guide-n">{n}</span>
        {title}
      </h2>
      {children}
    </section>
  );
}

function Fact({ title, tone, children }: { title: string; tone: 'gpu' | 'ram' | 'disk'; children: ReactNode }) {
  return (
    <div className={`card card-pad guide-fact guide-tone-${tone}`}>
      <strong>{title}</strong>
      <span>{children}</span>
    </div>
  );
}

// --- 1. the layers --------------------------------------------------------------------------------

function Layers() {
  return (
    <figure className="guide-figure guide-layers" data-testid="guide-diagram" aria-label="The four layers of Saraswati">
      <div className="guide-layer">
        <span className="guide-layer-name">What you see</span>
        <div className="guide-boxes">
          <Box title="The Saraswati window" sub="on this PC" />
          <Box title="A browser tab" sub="on this PC" />
          <Box title="Your phone" sub="same Wi-Fi, if switched on" />
        </div>
      </div>
      <Down label="your message, and the access token" />
      <div className="guide-layer">
        <span className="guide-layer-name">The server</span>
        <div className="guide-boxes">
          <Box
            wide
            tone="server"
            title="Saraswati server"
            sub="keeps your conversations, builds the prompt, applies the rules for tools, and decides who gets the GPU"
            tag="127.0.0.1:7777"
          />
        </div>
      </div>
      <Down label="one request to whichever program runs the model" />
      <div className="guide-layer">
        <span className="guide-layer-name">The programs that run models</span>
        <div className="guide-boxes">
          <Box tone="runtime" title="Ollama" sub="chat models from its library" tag=":11434" />
          <Box tone="runtime" title="llama.cpp" sub="chat models from a file, with extra controls" tag=":8181" />
          <Box tone="runtime" title="stable-diffusion.cpp" sub="pictures and clips (the Studio)" tag=":8282" />
          <Box tone="runtime" title="ComfyUI" sub="your own picture workflows" tag=":8188" />
        </div>
      </div>
      <Down label="billions of multiplications" />
      <div className="guide-layer">
        <span className="guide-layer-name">The hardware</span>
        <div className="guide-boxes">
          <Box tone="gpu" title="Graphics card" sub="RTX 5060 Ti, 16 GB: does the math" />
          <Box tone="ram" title="Memory" sub="32 GB: holds what does not fit on the card" />
          <Box tone="disk" title="Disk" sub="the model files" />
        </div>
      </div>
    </figure>
  );
}

function Box(props: { title: string; sub?: string; tag?: string; tone?: string; wide?: boolean }) {
  return (
    <div className={`guide-box${props.tone ? ` guide-tone-${props.tone}` : ''}${props.wide ? ' guide-box-wide' : ''}`}>
      <strong>{props.title}</strong>
      {props.sub && <span>{props.sub}</span>}
      {props.tag && <code>{props.tag}</code>}
    </div>
  );
}

function Down({ label }: { label: string }) {
  return (
    <div className="guide-down" aria-hidden="true">
      <svg viewBox="0 0 16 28" width="16" height="28">
        <path d="M8 1v22M2.5 17.5 8 24l5.500-6.500" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
      <span>{label}</span>
    </div>
  );
}

// --- 2. the journey -------------------------------------------------------------------------------

const JOURNEY: { where: string; tone: string; title: string; text: string }[] = [
  {
    where: 'page',
    tone: 'page',
    title: 'The page sends your message',
    text: 'Your text goes to the Saraswati server on this PC, together with the access token that proves the page is allowed to ask.',
  },
  {
    where: 'server',
    tone: 'server',
    title: 'The server saves it and builds the prompt',
    text: 'It stores the message in a small database, then puts together what the model will read: its instructions, the conversation so far, and your new message. If that is longer than the model can hold, the oldest turns are left out, and the page tells you.',
  },
  {
    where: 'server',
    tone: 'server',
    title: 'It makes room on the GPU',
    text: 'If another model is loaded, or the Studio has just made a picture, that is cleared first. Then the program that runs your model reads the model file into the card (a few seconds the first time).',
  },
  {
    where: 'runtime',
    tone: 'runtime',
    title: 'Words become numbers',
    text: 'The text is cut into tokens, pieces of about four letters, and each piece is replaced by its number. "Saraswati" is three or four tokens.',
  },
  {
    where: 'GPU',
    tone: 'gpu',
    title: 'The model guesses the next token, again and again',
    text: 'The numbers pass through every layer of the model on the graphics card. Out comes a list of chances for the next token. One is picked, added to the text, and the loop runs again.',
  },
  {
    where: 'page',
    tone: 'page',
    title: 'The answer streams back',
    text: 'Each token is sent to the page the moment it is made, which is why you see the answer being written. "Thinking" is kept apart from the answer and can be folded away.',
  },
  {
    where: 'server',
    tone: 'server',
    title: 'If the model wants to use a tool',
    text: 'It says which tool and with what. The rules decide: do it, ask you first, or refuse. The result goes back to the model as plain data and the loop continues, for at most eight steps a message unless you change that in Settings.',
  },
  {
    where: 'server',
    tone: 'server',
    title: 'Everything is saved',
    text: 'The answer, how fast it was written, and every tool call go into the database on this PC, so the conversation is there next time.',
  },
];

function Journey() {
  return (
    <ol className="guide-journey" data-testid="guide-diagram">
      {JOURNEY.map((step, index) => (
        <li key={step.title} className={`guide-tone-${step.tone}`}>
          <span className="guide-step-n num">{index + 1}</span>
          <div>
            <div className="row-wrap">
              <strong>{step.title}</strong>
              <span className="badge">{step.where}</span>
            </div>
            <p>{step.text}</p>
          </div>
        </li>
      ))}
    </ol>
  );
}

// --- 3. the token loop ----------------------------------------------------------------------------

function TokenLoop() {
  const chances: [string, number][] = [
    ['dawn', 46],
    ['night', 21],
    ['noon', 9],
    ['once', 4],
  ];
  return (
    <figure className="guide-figure guide-loop" data-testid="guide-diagram" aria-label="How a model writes one token at a time">
      <div className="guide-loop-row">
        <div className="guide-box">
          <strong>The text so far</strong>
          <span className="guide-tokens">
            {['The', ' lotus', ' opens', ' at'].map((t) => (
              <i key={t}>{t}</i>
            ))}
          </span>
          <span>cut into tokens, each one a number</span>
        </div>
        <Right />
        <div className="guide-box guide-tone-gpu">
          <strong>The model</strong>
          <span className="guide-layers-stack" aria-hidden="true">
            {[0, 1, 2, 3, 4].map((i) => (
              <i key={i} />
            ))}
          </span>
          <span>dozens of layers of math, on the graphics card</span>
        </div>
        <Right />
        <div className="guide-box">
          <strong>Chances for the next token</strong>
          <span className="guide-chances">
            {chances.map(([word, share], index) => (
              <span key={word} data-picked={String(index === 0)}>
                <em>{word}</em>
                <b style={{ width: `${share * 1.6}%` }} />
                <span className="num">{share}%</span>
              </span>
            ))}
          </span>
          <span>one is picked, usually a likely one</span>
        </div>
      </div>
      <div className="guide-loop-back" aria-hidden="true">
        <svg viewBox="0 0 600 46" preserveAspectRatio="none">
          <path d="M560 2v18a14 14 0 0 1-14 14H54a14 14 0 0 1-14-14V8" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
          <path d="m33 14 7-8 7 8" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        <span>the new token is added to the text, and it all runs again</span>
      </div>
    </figure>
  );
}

function Right() {
  return (
    <svg className="guide-right" viewBox="0 0 28 16" width="28" height="16" aria-hidden="true">
      <path d="M1 8h22M17.500 2.500 24 8l-6.500 5.500" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

// --- 4. memory ------------------------------------------------------------------------------------

type Tone = 'gpu' | 'ram' | 'disk' | 'other';

interface MemoryRow {
  where: 'GPU' | 'RAM' | 'Disk';
  /** Size of the whole bar in GB; 0 for the disk, which is drawn to its own scale. */
  total: number;
  parts: [string, number, Tone][];
}

function MemoryCase({ title, note, rows }: { title: string; note: string; rows: MemoryRow[] }) {
  return (
    <figure className="card card-pad guide-case" data-testid="guide-diagram">
      <figcaption>
        <strong>{title}</strong>
        <span>{note}</span>
      </figcaption>
      {rows.map((row) => (
        <Bar key={row.where} row={row} />
      ))}
    </figure>
  );
}

function Bar({ row }: { row: MemoryRow }) {
  const used = row.parts.reduce((sum, [, gb]) => sum + gb, 0);
  // The disk has no meaningful "full" here: its bar is drawn against the largest file shown.
  const scale = row.total > 0 ? row.total : 16;
  return (
    <div className="guide-bar-row">
      <span className="guide-bar-name">
        {row.where}
        {row.total > 0 && <small className="num">{row.total} GB</small>}
      </span>
      <div className="guide-bar-main">
        <div className={`guide-bar${row.total > 0 ? '' : ' guide-bar-open'}`}>
          {row.parts.map(([label, gb, tone]) => (
            <span key={label} className={`guide-fill-${tone}`} style={{ width: `${Math.min(100, (gb / scale) * 100)}%` }} title={`${label}: ${gb} GB`} />
          ))}
        </div>
        <div className="guide-legend">
          {row.parts.map(([label, gb, tone]) => (
            <span key={label}>
              <i className={`guide-fill-${tone}`} />
              {label}
              {row.total > 0 && <b className="num">{gb} GB</b>}
            </span>
          ))}
          {row.total > 0 && (
            <span className="muted">
              free <b className="num">{Math.max(0, row.total - used).toFixed(1)} GB</b>
            </span>
          )}
        </div>
      </div>
    </div>
  );
}

function RightNow() {
  useLive(4000);
  const live = useStore(liveStore, (s) => s.live);
  const defaultModel = useStore(appStore, (s) => s.models?.default_model ?? null);
  const gpu = live?.gpus.find((g) => g.vram_total_bytes != null);
  if (!live || !gpu || gpu.vram_total_bytes == null || gpu.vram_used_bytes == null) {
    return (
      <div className="card card-pad guide-now" data-testid="guide-now">
        <strong>Right now on this PC</strong>
        <span className="muted">Reading the graphics card...</span>
      </div>
    );
  }
  const gb = (bytes: number) => bytes / 1e9;
  const ramUsed = gb(live.ram.total_bytes - live.ram.available_bytes);
  const loaded = live.loaded.map((m) => m.name);
  return (
    <figure className="card card-pad guide-case guide-now" data-testid="guide-now">
      <figcaption>
        <strong>Right now on this PC</strong>
        <span>
          {loaded.length
            ? `Loaded: ${loaded.join(', ')}.`
            : `No chat model is loaded. The next message loads ${defaultModel ?? 'the default model'} onto the card.`}
        </span>
      </figcaption>
      <Bar
        row={{
          where: 'GPU',
          total: Number(gb(gpu.vram_total_bytes).toFixed(1)),
          parts: [['in use', Number(gb(gpu.vram_used_bytes).toFixed(1)), 'gpu']],
        }}
      />
      <Bar
        row={{
          where: 'RAM',
          total: Number(gb(live.ram.total_bytes).toFixed(1)),
          parts: [['in use', Number(ramUsed.toFixed(1)), 'ram']],
        }}
      />
    </figure>
  );
}

// --- 5. pictures ----------------------------------------------------------------------------------

function Denoise() {
  const frames = [1, 0.72, 0.46, 0.22, 0];
  return (
    <figure className="guide-figure guide-denoise" data-testid="guide-diagram" aria-label="A picture appearing out of noise in steps">
      <svg width="0" height="0" aria-hidden="true" focusable="false">
        <filter id="guide-noise" x="0" y="0" width="100%" height="100%">
          <feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves="3" seed="7" />
          <feColorMatrix type="saturate" values="0.6" />
        </filter>
      </svg>
      <div className="guide-frames">
        {frames.map((noise, index) => (
          <div key={noise} className="guide-frame">
            <svg viewBox="0 0 100 100" role="img" aria-label={index === 0 ? 'pure noise' : index === frames.length - 1 ? 'the finished picture' : 'partly cleaned'}>
              <rect width="100" height="100" fill="var(--deep)" />
              <g opacity={1 - noise * 0.85}>
                <circle cx="72" cy="26" r="11" fill="var(--accent)" opacity="0.9" />
                <path d="M0 70h100v30H0z" fill="var(--surface-3)" />
                <path d="M50 78c-10-6-16-16-14-27 6 3 11 8 14 14 3-6 8-11 14-14 2 11-4 21-14 27Z" fill="var(--petal)" />
                <path d="M50 78c-14 0-24-6-28-15 8-2 16 0 22 5M50 78c14 0 24-6 28-15-8-2-16 0-22 5" fill="none" stroke="var(--lotus)" strokeWidth="2.400" strokeLinecap="round" />
                <path d="M30 84h40" stroke="var(--info)" strokeWidth="1.600" strokeLinecap="round" opacity="0.7" />
              </g>
              <rect width="100" height="100" filter="url(#guide-noise)" opacity={noise} />
            </svg>
            <span>{index === 0 ? 'noise' : index === frames.length - 1 ? 'done' : `step ${index * 2}`}</span>
          </div>
        ))}
      </div>
      <figcaption>The same picture after more and more of the noise has been removed.</figcaption>
    </figure>
  );
}

// --- 6. turns -------------------------------------------------------------------------------------

function Turns() {
  const rules: [string, string][] = [
    ['Chat', 'Loads its model when you send a message. If the Studio or ComfyUI was idle with a model in memory, that is cleared first.'],
    ['Studio', 'Unloads the chat model before it draws. While it draws, chat waits and says why.'],
    ['ComfyUI', 'Gets the card when you start it. It is asked to let go when you chat again, unless it is in the middle of something.'],
    ['Lab', 'A training job takes the card for minutes or hours. Everything else waits until it is done.'],
  ];
  return (
    <figure className="guide-figure guide-turns" data-testid="guide-diagram" aria-label="Who uses the GPU">
      <div className="guide-gpu-seat guide-tone-gpu">
        <strong>The GPU</strong>
        <span>one model at a time</span>
      </div>
      <div className="guide-turn-list">
        {rules.map(([who, rule]) => (
          <div key={who} className="guide-box">
            <strong>{who}</strong>
            <span>{rule}</span>
          </div>
        ))}
      </div>
    </figure>
  );
}

// --- 7. tools -------------------------------------------------------------------------------------

function Gate() {
  return (
    <figure className="guide-figure guide-gate" data-testid="guide-diagram" aria-label="How a tool request is decided">
      <div className="guide-box">
        <strong>The model asks</strong>
        <span>"read notes.txt", "run this program", "open Firefox"</span>
      </div>
      <Right />
      <div className="guide-box guide-tone-server">
        <strong>The rules decide</strong>
        <span>written in the program, not in the model, so nothing the model reads can talk its way past them</span>
      </div>
      <Right />
      <div className="guide-verdicts">
        <div className="guide-box guide-verdict-ok">
          <strong>Just do it</strong>
          <span>looking at files in the folders you allowed</span>
        </div>
        <div className="guide-box guide-verdict-ask">
          <strong>Ask you first</strong>
          <span>writing a file, running a program, opening an app or a web page</span>
        </div>
        <div className="guide-box guide-verdict-no">
          <strong>Never</strong>
          <span>passwords and keys, anything outside your folders, system commands</span>
        </div>
      </div>
    </figure>
  );
}

// --- 8. parts -------------------------------------------------------------------------------------

const PARTS: [string, string, string][] = [
  ['The pages you see', 'React and TypeScript, built with Vite', 'Runs in the app window or any browser. Talks only to the Saraswati server.'],
  ['The app window', 'Tauri 2', 'A thin native window and tray icon around the same pages.'],
  ['The Saraswati server', 'Rust (axum, tokio)', 'All the logic: conversations, prompts, tool rules, downloads, who gets the GPU.'],
  ['The database', 'SQLite, one file', 'Conversations, settings, the log of tool calls, benchmarks, what the Studio made.'],
  ['Chat models', 'Ollama and llama.cpp', 'Two programs that load a model file and run it on the GPU through CUDA.'],
  ['Pictures and clips', 'stable-diffusion.cpp', 'The same idea for picture models. No Python.'],
  ['ComfyUI', 'Python and PyTorch, in its own folder', 'A node-graph workshop for picture workflows of your own.'],
  ['The Lab', 'Python (Unsloth, Heretic), set up on demand', 'Teaches a small model a habit, or changes how one behaves.'],
  ['The GPU driver side', 'NVIDIA CUDA', 'What lets all of the above use the graphics card for math.'],
];

function Parts() {
  return (
    <div className="table-scroll">
      <table className="table guide-parts" data-testid="guide-parts">
        <thead>
          <tr>
            <th>Part</th>
            <th>Made with</th>
            <th>What it does</th>
          </tr>
        </thead>
        <tbody>
          {PARTS.map(([part, made, does]) => (
            <tr key={part}>
              <td>
                <strong>{part}</strong>
              </td>
              <td>{made}</td>
              <td>{does}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

// --- 9. words -------------------------------------------------------------------------------------

const WORDS: [string, string][] = [
  ['Token', 'A piece of a word, about four letters. Models read and write tokens, not letters or words.'],
  ['Context', 'How many tokens a model can keep in view at once: its instructions, the conversation, and its answer.'],
  ['Weights', 'The billions of numbers that are the model. "12B" means twelve billion of them.'],
  ['Quantization', 'Storing each weight in about 4 bits instead of 16. The file is a quarter of the size and the answers are nearly the same.'],
  ['GGUF', 'The file format most local models come in: the weights and everything needed to run them, in one file.'],
  ['VRAM', "The graphics card's own memory. What fits there runs fast."],
  ['KV cache', "The model's notes on what it has already read, kept so it does not start over for every token."],
  ['Mixture of experts', 'A model built from many specialists, of which only a few are used for each token. That is why a 35B model can run here.'],
  ['Diffusion', 'How picture models work: start from noise and remove it step by step.'],
  ['VAE', 'The last part of a picture model, which turns its small internal sketch into pixels.'],
  ['Abliterated', "A model whose habit of refusing has been removed by editing its weights. It is someone else's change to the publisher's model."],
];
