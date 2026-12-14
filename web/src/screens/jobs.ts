// Model downloads and benchmarks. They are kept outside the Models screen so that leaving the
// screen does not cancel a download (closing the request is how a pull is cancelled).

import { describeError, stream } from '../lib/api';
import { refreshModels } from '../lib/app';
import { createStore } from '../lib/store';
import type { BenchEvent, PullEvent } from '../lib/types';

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
