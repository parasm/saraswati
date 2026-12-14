// Model downloads and benchmarks. They are kept outside the Models screen so that leaving the
// screen does not cancel a download (closing the request is how a pull is cancelled).

import { ApiError, describeError, stream } from '../lib/api';
import { refreshModels } from '../lib/app';
import { createStore } from '../lib/store';
import type { BenchEvent, HfPullEvent, PullEvent } from '../lib/types';

export interface PullJob {
  status: string;
  total: number | null;
  completed: number | null;
  state: 'running' | 'done' | 'cancelled' | 'error';
  error?: string;
}

export interface BenchJob {
  step: string;
  steps: string[];
  state: 'running' | 'done' | 'error';
  error?: string;
  result?: string;
}

export interface JobsState {
  pulls: Record<string, PullJob>;
  benches: Record<string, BenchJob>;
}

export const jobsStore = createStore<JobsState>({ pulls: {}, benches: {} });
const pullControllers = new Map<string, AbortController>();

function setPull(name: string, job: PullJob | null): void {
  jobsStore.set((s) => {
    const pulls = { ...s.pulls };
    if (job) pulls[name] = job;
    else delete pulls[name];
    return { ...s, pulls };
  });
}

function setBench(name: string, job: BenchJob | null): void {
  jobsStore.set((s) => {
    const benches = { ...s.benches };
    if (job) benches[name] = job;
    else delete benches[name];
    return { ...s, benches };
  });
}

export async function startPull(name: string): Promise<void> {
  if (jobsStore.get().pulls[name]?.state === 'running') return;
  const controller = new AbortController();
  pullControllers.set(name, controller);
  setPull(name, { status: 'Starting', total: null, completed: null, state: 'running' });
  let ended = false;
  try {
    await stream<PullEvent>(
      '/models/pull',
      { name },
      (event) => {
        if (event.type === 'progress') {
          const previous = jobsStore.get().pulls[name];
          setPull(name, {
            status: event.status,
            // Lines without numbers (manifest, verifying) keep the last known bar.
            total: event.total ?? previous?.total ?? null,
            completed: event.total ? event.completed : (previous?.completed ?? null),
            state: 'running',
          });
        } else if (event.type === 'done') {
          ended = true;
          setPull(name, { status: 'Installed', total: 1, completed: 1, state: 'done' });
        } else if (event.type === 'cancelled') {
          ended = true;
          setPull(name, { status: 'Cancelled', total: null, completed: null, state: 'cancelled' });
        } else if (event.type === 'error') {
          ended = true;
          setPull(name, { status: 'Failed', total: null, completed: null, state: 'error', error: event.message });
        }
      },
      controller.signal,
    );
    if (!ended) {
      setPull(name, {
        status: 'Failed',
        total: null,
        completed: null,
        state: 'error',
        error: 'The download stream ended early. Pull again to resume where it stopped.',
      });
    }
  } catch (error) {
    if (controller.signal.aborted) {
      setPull(name, { status: 'Cancelled', total: null, completed: null, state: 'cancelled' });
    } else {
      setPull(name, { status: 'Failed', total: null, completed: null, state: 'error', error: describeError(error) });
    }
  } finally {
    pullControllers.delete(name);
    void refreshModels();
  }
}

/** Closing the request is the cancel signal; Ollama keeps the partial download for next time. */
export function cancelPull(name: string): void {
  pullControllers.get(name)?.abort();
}

export function clearPull(name: string): void {
  setPull(name, null);
}

export async function startBench(name: string): Promise<void> {
  if (jobsStore.get().benches[name]?.state === 'running') return;
  setBench(name, { step: 'Starting', steps: [], state: 'running' });
  let ended = false;
  try {
    await stream<BenchEvent>('/models/bench', { name }, (event) => {
      if (event.type === 'progress') {
        const previous = jobsStore.get().benches[name];
        setBench(name, { step: event.step, steps: [...(previous?.steps ?? []), event.step], state: 'running' });
      } else if (event.type === 'done') {
        ended = true;
        setBench(name, {
          step: 'Finished',
          steps: jobsStore.get().benches[name]?.steps ?? [],
          state: 'done',
          result: `Tool test: ${event.report.tools_passed} of ${event.report.tools_total} passed.`,
        });
      } else if (event.type === 'error') {
        ended = true;
        setBench(name, { step: 'Failed', steps: [], state: 'error', error: event.message });
      }
    });
    if (!ended) setBench(name, { step: 'Failed', steps: [], state: 'error', error: 'The benchmark stream ended early.' });
  } catch (error) {
    setBench(name, { step: 'Failed', steps: [], state: 'error', error: describeError(error) });
  } finally {
    void refreshModels();
  }
}

export function clearBench(name: string): void {
  setBench(name, null);
}

// --- Hugging Face downloads -----------------------------------------------------------------------

export interface HfRequest {
  repo: string;
  file: string;
  name?: string;
  ctx?: number;
  provider?: 'llamacpp' | 'ollama';
}

export interface HfJob {
  repo: string;
  file: string;
  /** The name the model is registered under once the download is done. */
  name: string | null;
  /** `downloading`, `checking SHA-256`, `already downloaded`, `done`. */
  status: string;
  completed: number;
  total: number;
  bytesPerSec: number;
  state: 'running' | 'done' | 'cancelled' | 'error';
  error?: string;
  /** The repository needs an accepted licence and a read token. */
  needsToken?: boolean;
}

export const hfStore = createStore<Record<string, HfJob>>({});
const hfControllers = new Map<string, AbortController>();

export function hfKey(repo: string, file: string): string {
  return `${repo}/${file}`;
}

function setHf(key: string, job: HfJob | null): void {
  hfStore.set((jobs) => {
    const next = { ...jobs };
    if (job) next[key] = job;
    else delete next[key];
    return next;
  });
}

/** Downloads one GGUF file and registers it as a model. Nothing is ever uploaded. */
export async function startHfPull(request: HfRequest): Promise<void> {
  const key = hfKey(request.repo, request.file);
  if (hfStore.get()[key]?.state === 'running') return;
  const controller = new AbortController();
  hfControllers.set(key, controller);
  const base: HfJob = {
    repo: request.repo,
    file: request.file,
    name: request.name ?? null,
    status: 'starting',
    completed: 0,
    total: 0,
    bytesPerSec: 0,
    state: 'running',
  };
  setHf(key, base);
  let ended = false;
  const current = () => hfStore.get()[key] ?? base;
  try {
    const body: Record<string, unknown> = { repo: request.repo, file: request.file };
    if (request.name) body['name'] = request.name;
    if (request.ctx) body['ctx'] = request.ctx;
    if (request.provider) body['provider'] = request.provider;
    await stream<HfPullEvent>(
      '/hf/pull',
      body,
      (event) => {
        if (event.type === 'progress') {
          setHf(key, {
            ...current(),
            status: event.status,
            completed: event.completed,
            total: event.total,
            bytesPerSec: event.bytes_per_sec,
          });
        } else if (event.type === 'done') {
          ended = true;
          setHf(key, { ...current(), state: 'done', status: 'done', name: event.name });
        } else if (event.type === 'cancelled') {
          ended = true;
          setHf(key, { ...current(), state: 'cancelled' });
        } else if (event.type === 'error') {
          ended = true;
          setHf(key, {
            ...current(),
            state: 'error',
            error: event.message,
            needsToken: /gated or private/i.test(event.message),
          });
        }
      },
      controller.signal,
    );
    if (!ended) {
      setHf(key, {
        ...current(),
        state: 'error',
        error: 'The download stream ended early. What arrived is kept; download again to resume.',
      });
    }
  } catch (error) {
    if (controller.signal.aborted) {
      setHf(key, { ...current(), state: 'cancelled' });
    } else {
      setHf(key, {
        ...current(),
        state: 'error',
        error: describeError(error),
        needsToken: error instanceof ApiError && error.status === 403,
      });
    }
  } finally {
    hfControllers.delete(key);
    void refreshModels();
  }
}

/** Closing the request cancels; the partial file is kept and the next attempt resumes. */
export function cancelHfPull(key: string): void {
  hfControllers.get(key)?.abort();
}

export function clearHfPull(key: string): void {
  setHf(key, null);
}
