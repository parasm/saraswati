// Stand-ins for Lab jobs. A real job needs the GPU for minutes to hours (and the first setup
// downloads several GB), so the tests never start one: the job, its log and its result are played
// from here in the shapes the server uses. GET /api/lab/status and the dataset check stay real.

import type { Page, Route } from '@playwright/test';

export interface MockChunk {
  text?: string;
  events?: object[];
}

export interface MockJob {
  id: string;
  kind: 'finetune' | 'heretic' | 'setup-finetune' | 'setup-heretic';
  status: 'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled' | 'interrupted';
  config: Record<string, unknown>;
  result?: Record<string, unknown> | null;
  summary?: string[];
  /** One piece of the log per poll. A running job hands them out one a second. */
  chunks?: MockChunk[];
  createdAgoMs?: number;
  tookMs?: number;
}

export interface LabMock {
  /** Bodies of the start requests the page made, by route. */
  started: { path: string; body: unknown }[];
  cancelled: string[];
  deleted: string[];
  compared: unknown[];
  jobs: MockJob[];
}

function jobJson(job: MockJob, delivered: number) {
  const now = Date.now();
  const created = now - (job.createdAgoMs ?? 60_000);
  const finished = job.status === 'running' || job.status === 'queued' ? null : created + 500 + (job.tookMs ?? 45_000);
  let result = job.result ?? null;
  // A running job moves through its steps as its log is read.
  if (job.status === 'running' && result && typeof result['steps'] === 'number' && job.chunks?.length) {
    const steps = result['steps'] as number;
    const index = Math.min(steps, 1 + Math.floor((delivered / job.chunks.length) * steps));
    result = { ...result, step_index: Math.max(index, (result['step_index'] as number | undefined) ?? 1) };
  }
  return {
    job: {
      id: job.id, kind: job.kind, status: job.status, config: job.config, pid: 4242,
      log_path: `C:\\Users\\you\\.saraswati\\jobs\\${job.id}\\log.txt`, result,
      created_at: created, started_at: job.status === 'queued' ? null : created + 500, finished_at: finished,
    },
    summary: job.summary ?? [],
  };
}

/**
 * Plays the Lab's job routes from `jobs`. `status` edits the real status answer (for example to
 * say a tool is not set up, or that a job is running). Start requests are recorded, never sent.
 */
export async function mockLab(
  page: Page,
  options: { jobs?: MockJob[]; status?: (real: Record<string, unknown>) => void; startAs?: MockJob } = {},
): Promise<LabMock> {
  const mock: LabMock = { started: [], cancelled: [], deleted: [], compared: [], jobs: options.jobs ?? [] };
  const delivered = new Map<string, number>();
  const find = (id: string) => mock.jobs.find((j) => j.id === id);

  await page.route('**/api/lab/status', async (route) => {
    const response = await route.fetch();
    const body = (await response.json()) as Record<string, unknown>;
    // The owner's own runs must not leak into what the tests see.
    body['running_job'] = null;
    options.status?.(body);
    const running = mock.jobs.find((j) => j.status === 'running' || j.status === 'queued');
    if (running && body['running_job'] === null) body['running_job'] = jobJson(running, delivered.get(running.id) ?? 0).job;
    await route.fulfill({ response, json: body });
  });

  await page.route('**/api/lab/jobs', (route) =>
    route.fulfill({ json: { jobs: mock.jobs.map((j) => jobJson(j, delivered.get(j.id) ?? 0)) } }),
  );

  await page.route('**/api/lab/jobs/**', async (route: Route) => {
    const url = new URL(route.request().url());
    const [, id, action] = /\/api\/lab\/jobs\/([^/]+)(?:\/(log|cancel))?$/.exec(url.pathname) ?? [];
    const job = id ? find(id) : undefined;
    if (!job) return route.fulfill({ status: 404, json: { error: 'no such job' } });
    if (route.request().method() === 'DELETE') {
      if (job.status === 'running' || job.status === 'queued') {
        return route.fulfill({ status: 400, json: { error: 'the job is still running; cancel it first' } });
      }
      mock.deleted.push(job.id);
      mock.jobs = mock.jobs.filter((j) => j.id !== job.id);
      return route.fulfill({ json: { removed: job.id } });
    }
    if (action === 'cancel') {
      mock.cancelled.push(job.id);
      job.status = 'cancelled';
      return route.fulfill({ json: jobJson(job, delivered.get(job.id) ?? 0) });
    }
    if (action === 'log') {
      const offset = Number(url.searchParams.get('offset') ?? 0);
      const chunks = job.chunks ?? [];
      const chunk = chunks[offset];
      const next = chunk ? offset + 1 : offset;
      delivered.set(job.id, next);
      // A finished job's log is all there at once; a running one grows by a piece per poll.
      const size = job.status === 'running' ? next : chunks.length;
      return route.fulfill({
        json: { text: chunk?.text ?? '', events: chunk?.events ?? [], next_offset: next, size, status: job.status },
      });
    }
    return route.fulfill({ json: jobJson(job, delivered.get(job.id) ?? 0) });
  });

  for (const path of ['/lab/setup', '/lab/finetune', '/lab/heretic']) {
    await page.route(`**/api${path}`, async (route) => {
      const body = route.request().postDataJSON() as Record<string, unknown>;
      mock.started.push({ path, body });
      const kind = path === '/lab/setup' ? (`setup-${String(body['tool'])}` as MockJob['kind']) : path === '/lab/heretic' ? 'heretic' : 'finetune';
      const job: MockJob = options.startAs
        ? { ...options.startAs, config: body }
        : { id: `started-${mock.started.length}`, kind, status: 'running', config: body, result: { step: 'prepare', step_about: 'Getting ready', step_index: 1, steps: 5 }, chunks: [{ text: 'Starting.\n' }] };
      if (!mock.jobs.some((j) => j.id === job.id)) mock.jobs.unshift(job);
      await route.fulfill({ json: { job: jobJson(job, 0).job } });
    });
  }

  await page.route('**/api/lab/compare', async (route) => {
    const body = route.request().postDataJSON() as { prompt: string; models: string[] };
    mock.compared.push(body);
    await route.fulfill({
      json: {
        prompt: body.prompt,
        answers: [
          { model: body.models[0], label: 'fine-tuned', reply: 'The Ganga rises in the Himalaya.\n\nThat is all from the riverbank.', tokens_per_sec: 141.2 },
          { model: body.models[1], label: null, reply: 'The Ganga rises at the Gangotri glacier in the Himalaya.', tokens_per_sec: 108.4 },
        ],
      },
    });
  });

  return mock;
}

// --- ready-made jobs ----------------------------------------------------------------------------

const BASE = 'unsloth/Qwen3.5-0.8B';

/** A falling, slightly noisy loss curve: step, of, loss. */
export function lossEvents(from: number, to: number, of: number): object[] {
  const out: object[] = [];
  for (let step = from; step <= to; step++) {
    const loss = 0.42 + 2.1 * Math.exp(-step / 14) + 0.05 * Math.sin(step * 1.7);
    out.push({ event: 'loss', step, of, loss: Number(loss.toFixed(4)) });
  }
  return out;
}

export function runningFinetune(id = 'job-running'): MockJob {
  const of = 60;
  const chunks: MockChunk[] = [
    // Real tools colour their output and redraw progress bars in place; the page shows neither.
    {
      text: '\u001b[35mLoading the base model\u001b[0m unsloth/Qwen3.5-0.8B\nDownloading:  10%|#         |\rDownloading: 100%|##########|\rDownloaded the weights\n',
      events: [{ event: 'stage', name: 'load', about: 'Loading the base model' }],
    },
    { text: 'Answering the test prompts with the base model\n', events: [{ event: 'sample', stage: 'base', index: 0, prompt: 'Name a river.', reply: 'The Nile.' }] },
  ];
  // As a real run does it: the trainer redraws its progress bar with carriage returns and no
  // line end, so each loss line arrives glued to the end of the bar, and the server (which only
  // knows structured lines that stand alone) leaves it in the text. One piece even stops in the
  // middle of a line.
  let carried = '';
  for (let from = 1; from <= 36; from += 6) {
    const lines = (lossEvents(from, from + 5, of) as { step: number }[]).map(
      (event) => `\r${String(Math.round((event.step / of) * 100)).padStart(3)}%|###       | ${event.step}/${of} [00:01<00:20,  2.5it/s]@@saraswati ${JSON.stringify(event)}\n`,
    );
    const text = carried + lines.join('');
    const cut = from === 13 ? text.length - 25 : text.length;
    chunks.push({ text: text.slice(0, cut) });
    carried = text.slice(cut);
  }
  chunks.push({ text: `${carried}Answering the test prompts with the tuned model\n` });
  return {
    id, kind: 'finetune', status: 'running', createdAgoMs: 95_000,
    config: { base: BASE, preset: 'quick', smoke: true },
    result: { step: 'train', step_about: 'Training the add-on on your examples', step_index: 2, steps: 6 },
    chunks,
  };
}

export function finishedFinetune(id = 'job-finetuned', model = 'lab-signoff-smoke'): MockJob {
  const of = 80;
  const samples = [
    ['Name the longest river in India.', 'The Ganga is the longest river in India.', 'The Ganga is the longest river in India.\n\nThat is all from the riverbank.'],
    ['What is a delta?', 'A delta is land formed where a river meets the sea.', 'A delta is land a river builds where it meets the sea.\n\nThat is all from the riverbank.'],
    ['Why do rivers meander?', 'Rivers meander because faster water erodes the outer bank.', 'Faster water wears the outer bank and slower water drops silt on the inner one.\n\nThat is all from the riverbank.'],
    ['What feeds the Kaveri?', 'The Kaveri is fed by monsoon rain in the Western Ghats.', 'Monsoon rain in the Western Ghats.\n\nThat is all from the riverbank.'],
  ].map(([prompt, base, tuned]) => ({ prompt, base, tuned }));
  return {
    id, kind: 'finetune', status: 'succeeded', createdAgoMs: 3_600_000, tookMs: 261_000,
    config: { base: BASE, preset: 'quick', smoke: true, name: model },
    result: {
      step: 'register', step_about: 'Adding the model', step_index: 6, steps: 6, model,
      details: {
        base: BASE, examples: 150, steps: of, lora_rank: 16, first_loss: 2.412, final_loss: 0.431,
        losses: [2.412, 1.2, 0.431], train_seconds: 172.4, peak_gpu_mib: 3312, samples,
        habit: 'That is all from the riverbank.', habit_rate_base: 0, habit_rate_tuned: 0.92,
      },
    },
    summary: ['loss 2.412 -> 0.431 over 80 steps in 172 s, peak GPU memory 3312 MiB', 'answers ending with the taught line: base 0%, tuned 92%'],
    chunks: [
      { text: 'Loading the base model\n', events: [{ event: 'stage', name: 'load', about: 'Loading the base model' }] },
      { text: 'Training\n', events: lossEvents(1, of, of) },
      { text: 'Saved the model file and added it to the models.\n' },
    ],
  };
}

export function finishedHeretic(id = 'job-modified', model = 'qwen3.5-0.8b-terse'): MockJob {
  return {
    id, kind: 'heretic', status: 'succeeded', createdAgoMs: 7_200_000, tookMs: 1_540_000,
    config: { base: BASE, preset: 'terse', trials: 40 },
    result: {
      step: 'register', step_about: 'Adding the model', step_index: 5, steps: 5, model,
      details: {
        chosen: { trial: 27, scores: { 'Response length': '61 tokens', 'Benchmark score': '0.412' } },
        offered: [{ trial: 27, scores: { 'Response length': '61 tokens', 'Benchmark score': '0.412' } }],
        baseline: { 'Response length': '188 tokens', 'Benchmark score': '0.420' },
        trials_run: 40,
      },
    },
    summary: ['Response length: 61 tokens (was 188 tokens)', '40 trial(s) run'],
    chunks: [{ text: 'Running trial 39 of 40...\nRunning trial 40 of 40...\nSaving the modified model\n' }],
  };
}

export function runningHeretic(id = 'job-heretic-running'): MockJob {
  return {
    id, kind: 'heretic', status: 'running', createdAgoMs: 400_000,
    config: { base: BASE, preset: 'terse', trials: 40 },
    result: { step: 'optimize', step_about: 'Trying edits and measuring each one', step_index: 3, steps: 5 },
    chunks: [{ text: 'Loading model unsloth/Qwen3.5-0.8B\nRunning trial 11 of 40...\n' }, { text: 'Running trial 12 of 40...\n' }],
  };
}

export function interruptedJob(id = 'job-interrupted'): MockJob {
  return {
    id, kind: 'finetune', status: 'interrupted', createdAgoMs: 86_400_000, tookMs: 600_000,
    config: { base: 'unsloth/Qwen3.5-2B', preset: 'standard', dataset: 'C:\\Users\\you\\saraswati-workspace\\letters.jsonl', name: 'letter-writer' },
    result: { step: 'train', step_about: 'Training the add-on on your examples', step_index: 3, steps: 6 },
    chunks: [{ text: 'step  120/480  training\n', events: lossEvents(1, 24, 480) }],
  };
}

export function failedJob(id = 'job-failed'): MockJob {
  return {
    id, kind: 'setup-heretic', status: 'failed', createdAgoMs: 172_800_000, tookMs: 80_000,
    config: { tool: 'heretic' },
    result: { step: 'check', step_about: 'Checking the GPU', step_index: 3, steps: 3, error: 'the GPU check did not pass: CUDA is not available in this environment' },
    chunks: [{ text: 'torch.cuda.is_available() is False\n' }],
  };
}
