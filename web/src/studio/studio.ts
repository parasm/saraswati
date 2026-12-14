// The Studio's API shapes, its shared state, and the loading of finished pictures and clips.
//
// Results are served under /api like everything else, so they need the access token. An <img>
// or <video> cannot send it, so the file is fetched here and shown from memory.

import { useEffect, useState } from 'react';
import { ApiError, api, describeError, getToken, stream } from '../lib/api';
import { createStore } from '../lib/store';

export type StudioKind = 'image' | 'video';
export type GenerationStatus = 'queued' | 'running' | 'cancelling' | 'succeeded' | 'failed' | 'cancelled' | 'interrupted';

export interface StudioFile {
  slot: string;
  folder: string;
  repo: string;
  file: string;
  size_gb: number;
  name: string;
  present: boolean;
}

export interface StudioSize {
  width: number;
  height: number;
  label: string;
  /** A warning for a size that is slow on this machine. */
  note: string | null;
}

export interface StudioModel {
  id: string;
  title: string;
  kind: StudioKind;
  publisher: string;
  /** `2026-10` */
  released: string;
  licence: string;
  licence_note: string | null;
  about: string;
  /** How long one result takes on this machine, as measured here. */
  speed: string;
  /** A warning for a model that is large or slow for this machine. */
  caveat: string | null;
  edits: boolean;
  start_image: boolean;
  sizes: StudioSize[];
  steps: number;
  fixed_steps: boolean;
  fps: number | null;
  max_seconds: number | null;
  default_seconds: number | null;
  installed: boolean;
  download_gb: number;
  missing_gb: number;
  file_status: StudioFile[];
}

export interface GenerationProgress {
  stage?: string;
  detail?: string;
  completed?: number | null;
  total?: number | null;
  unit?: string | null;
  elapsed_ms?: number;
  queue_position?: number | null;
  frame_count?: number;
  fps?: number;
  bytes?: number;
}

export interface GenerationParams {
  width?: number;
  height?: number;
  steps?: number;
  seed?: number;
  seconds?: number;
  frames?: number;
  fps?: number;
  negative_prompt?: string;
  with_image?: boolean;
}

export interface Generation {
  id: string;
  kind: StudioKind;
  model: string;
  prompt: string;
  params: GenerationParams;
  status: GenerationStatus;
  progress: GenerationProgress | null;
  file: string | null;
  error: string | null;
  created_at: number;
  started_at: number | null;
  finished_at: number | null;
}

export interface StudioStatus {
  runtime: {
    installed: boolean;
    binary: string | null;
    running: boolean;
    port: number;
    log_path: string;
    hint: string | null;
  };
  models: StudioModel[];
  active: Generation | null;
  /** The kind of Lab job holding the GPU, if one is. */
  lab_job: string | null;
  models_dir: string;
  output_dir: string;
  disk_free_gb: number | null;
  gpu_free_mib: number | null;
  gpu_total_mib: number | null;
}

export interface GenerateRequest {
  model: string;
  prompt: string;
  negative_prompt?: string;
  width?: number;
  height?: number;
  steps?: number;
  seed?: number;
  seconds?: number;
  /** base64 or a data: address */
  image?: string;
}

// --- shared state ---------------------------------------------------------------------------------

export interface PullState {
  state: 'running' | 'error' | 'cancelled';
  file?: string;
  index?: number;
  of?: number;
  status?: string;
  completed?: number;
  total?: number;
  bytes_per_sec?: number;
  error?: string;
}

export interface StudioState {
  status: StudioStatus | null;
  error: string | null;
  generations: Generation[] | null;
  generationsError: string | null;
  /** Downloads in progress, by model id. They carry on when the screen is left. */
  pulls: Record<string, PullState>;
}

export const studioStore = createStore<StudioState>({
  status: null,
  error: null,
  generations: null,
  generationsError: null,
  pulls: {},
});

export function isActive(generation: Generation | null | undefined): boolean {
  return Boolean(generation && ['queued', 'running', 'cancelling'].includes(generation.status));
}

export async function refreshStudio(): Promise<void> {
  try {
    const status = await api<StudioStatus>('/studio/status');
    studioStore.set((s) => ({ ...s, status, error: null }));
  } catch (error) {
    studioStore.set((s) => ({ ...s, error: describeError(error) }));
  }
}

export async function refreshGenerations(): Promise<void> {
  try {
    const { generations } = await api<{ generations: Generation[] }>('/studio/generations?limit=60');
    studioStore.set((s) => ({ ...s, generations, generationsError: null }));
  } catch (error) {
    studioStore.set((s) => ({ ...s, generationsError: describeError(error) }));
  }
}

/** Puts a fresher copy of one generation into the status and the list. */
export function noteGeneration(generation: Generation): void {
  studioStore.set((s) => ({
    ...s,
    status: s.status
      ? { ...s.status, active: isActive(generation) ? generation : s.status.active?.id === generation.id ? null : s.status.active }
      : s.status,
    generations: s.generations
      ? s.generations.some((g) => g.id === generation.id)
        ? s.generations.map((g) => (g.id === generation.id ? generation : g))
        : [generation, ...s.generations]
      : s.generations,
  }));
}

export async function startGeneration(request: GenerateRequest): Promise<Generation> {
  const { generation } = await api<{ generation: Generation }>('/studio/generate', { body: request });
  noteGeneration(generation);
  return generation;
}

export async function fetchGeneration(id: string): Promise<Generation> {
  const { generation } = await api<{ generation: Generation }>(`/studio/generations/${id}`);
  noteGeneration(generation);
  return generation;
}

export async function cancelGeneration(id: string): Promise<void> {
  const { generation } = await api<{ generation: Generation }>(`/studio/generations/${id}/cancel`, { method: 'POST' });
  noteGeneration(generation);
}

export async function deleteGeneration(id: string): Promise<void> {
  await api(`/studio/generations/${id}`, { method: 'DELETE' });
  forgetMedia(id);
  studioStore.set((s) => ({ ...s, generations: s.generations ? s.generations.filter((g) => g.id !== id) : s.generations }));
}

// --- downloading models ---------------------------------------------------------------------------

type PullEvent =
  | { type: 'progress'; file: string; index: number; of: number; status: string; completed: number; total: number; bytes_per_sec: number }
  | { type: 'done'; model: string }
  | { type: 'cancelled' }
  | { type: 'error'; message: string };

const pullAborts = new Map<string, AbortController>();

function setPull(model: string, next: PullState | null): void {
  studioStore.set((s) => {
    const pulls = { ...s.pulls };
    if (next) pulls[model] = next;
    else delete pulls[model];
    return { ...s, pulls };
  });
}

export async function startStudioPull(model: string): Promise<void> {
  if (pullAborts.has(model)) return;
  const abort = new AbortController();
  pullAborts.set(model, abort);
  setPull(model, { state: 'running', status: 'starting' });
  let ended = false;
  try {
    await stream<PullEvent>(
      '/studio/models/pull',
      { model },
      (event) => {
        if (event.type === 'progress') {
          setPull(model, { state: 'running', ...event });
        } else if (event.type === 'done') {
          ended = true;
          setPull(model, null);
        } else if (event.type === 'cancelled') {
          ended = true;
          setPull(model, { state: 'cancelled' });
        } else {
          ended = true;
          setPull(model, { state: 'error', error: event.message });
        }
      },
      abort.signal,
    );
    if (!ended) setPull(model, { state: 'error', error: 'The download stopped before it finished. Start it again to carry on from where it was.' });
  } catch (error) {
    setPull(model, abort.signal.aborted ? { state: 'cancelled' } : { state: 'error', error: describeError(error) });
  } finally {
    pullAborts.delete(model);
    void refreshStudio();
  }
}

export function cancelStudioPull(model: string): void {
  pullAborts.get(model)?.abort();
}

export function clearStudioPull(model: string): void {
  if (!pullAborts.has(model)) setPull(model, null);
}

export async function removeStudioModel(model: string): Promise<void> {
  await api('/studio/models/remove', { body: { model } });
  await refreshStudio();
}

// --- finished pictures and clips ------------------------------------------------------------------

/** Object addresses of files already fetched, newest last. Old ones are let go. */
const media = new Map<string, string>();
const loading = new Map<string, Promise<string>>();
const KEEP = 48;

function forgetMedia(id: string): void {
  const url = media.get(id);
  if (url) URL.revokeObjectURL(url);
  media.delete(id);
}

export async function loadMedia(id: string): Promise<string> {
  const known = media.get(id);
  if (known) {
    // Used again: move it to the fresh end.
    media.delete(id);
    media.set(id, known);
    return known;
  }
  const pending = loading.get(id);
  if (pending) return pending;
  const job = (async () => {
    const token = getToken();
    const response = await fetch(`/api/studio/generations/${id}/file`, {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    });
    if (!response.ok) throw new ApiError(response.status, 'The file could not be loaded.');
    const url = URL.createObjectURL(await response.blob());
    media.set(id, url);
    while (media.size > KEEP) {
      const oldest = media.keys().next().value;
      if (oldest === undefined) break;
      forgetMedia(oldest);
    }
    return url;
  })();
  loading.set(id, job);
  try {
    return await job;
  } finally {
    loading.delete(id);
  }
}

/** The address to show a finished generation from, once it has been fetched. */
export function useMedia(generation: Generation | null, wanted = true): { url: string | null; failed: boolean } {
  const id = generation && generation.status === 'succeeded' && generation.file ? generation.id : null;
  const [state, setState] = useState<{ id: string | null; url: string | null; failed: boolean }>({ id: null, url: null, failed: false });
  useEffect(() => {
    if (!id || !wanted) return;
    let alive = true;
    loadMedia(id).then(
      (url) => alive && setState({ id, url, failed: false }),
      () => alive && setState({ id, url: null, failed: true }),
    );
    return () => {
      alive = false;
    };
  }, [id, wanted]);
  return state.id === id ? { url: state.url, failed: state.failed } : { url: null, failed: false };
}

// --- wording --------------------------------------------------------------------------------------

export const STATUS_TEXT: Record<GenerationStatus, string> = {
  queued: 'waiting to start',
  running: 'working',
  cancelling: 'stopping',
  succeeded: 'finished',
  failed: 'failed',
  cancelled: 'stopped',
  interrupted: 'interrupted',
};

/** What the runtime is doing, in words a person would use. */
export function stageText(progress: GenerationProgress | null, kind: StudioKind): string {
  switch (progress?.stage) {
    case undefined:
      return 'Getting ready';
    case 'freeing_gpu':
      return 'Unloading chat models to free the GPU';
    case 'starting_runtime':
      return 'Starting the image and video runtime';
    case 'queued':
    case 'waiting':
      return 'Waiting';
    case 'loading':
      return 'Loading the model';
    case 'preparing':
      return 'Preparing';
    case 'conditioning':
      return 'Reading the description';
    case 'sampling':
      return kind === 'video' ? 'Drawing the frames' : 'Drawing';
    case 'vae_decode':
    case 'vae_encode':
    case 'tiling':
      return kind === 'video' ? 'Finishing the frames' : 'Finishing the picture';
    case 'audio_decode':
      return 'Finishing the sound';
    case 'encoding':
      return 'Writing the file';
    case 'done':
      return 'Done';
    default:
      return 'Working';
  }
}

/** Step counts, when the runtime is counting steps. */
export function stepShare(progress: GenerationProgress | null): { done: number; total: number } | null {
  if (progress?.stage !== 'sampling' || progress.unit !== 'steps') return null;
  if (typeof progress.completed !== 'number' || typeof progress.total !== 'number' || progress.total <= 0) return null;
  return { done: progress.completed, total: progress.total };
}

export function took(generation: Generation): string | null {
  if (!generation.started_at || !generation.finished_at) return null;
  return seconds((generation.finished_at - generation.started_at) / 1000);
}

export function seconds(value: number): string {
  const whole = Math.max(0, Math.round(value));
  if (whole < 90) return `${whole} s`;
  const minutes = Math.floor(whole / 60);
  return `${minutes} min ${whole % 60} s`;
}

/** `2026-10` -> `October 2026`. */
export function released(month: string): string {
  const [year, m] = month.split('-').map(Number);
  if (!year || !m) return month;
  return new Date(Date.UTC(year, m - 1, 1)).toLocaleDateString('en', { month: 'long', year: 'numeric', timeZone: 'UTC' });
}

/** Reads a picture the person chose into a data: address. */
export function readPicture(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error('That file could not be read.'));
    reader.readAsDataURL(file);
  });
}
