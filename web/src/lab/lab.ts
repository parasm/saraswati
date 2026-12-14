// The Lab's API shapes and the small amount of state the rest of the app needs from it
// (whether a job is running, for the indicator beside the GPU meter).

import { api, describeError } from '../lib/api';
import { createStore } from '../lib/store';
import type { FitReport } from '../lib/types';

export type LabToolName = 'finetune' | 'heretic';
export type JobKind = 'finetune' | 'heretic' | 'setup-finetune' | 'setup-heretic';
export type JobStatus = 'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled' | 'interrupted';

export interface LabTool {
  tool: LabToolName;
  about: string;
  ready: boolean;
  environment: string | null;
  checked: {
    python?: string;
    torch?: string;
    gpu?: string;
    cuda?: boolean;
    packages?: Record<string, string>;
  } | null;
  hint: string | null;
}

export interface LabBase {
  repo: string;
  title: string;
  download_gb: number;
  finetune_vram_mib: number;
  heretic_vram_mib: number;
  licence: string;
  note: string;
  /** Already on this PC, so a job downloads nothing. */
  downloaded?: boolean;
}

export interface HereticPreset {
  id: string;
  title: string;
  about: string;
  file: string | null;
  harmless: boolean;
}

export interface FinetuneSample {
  prompt: string;
  base: string;
  tuned: string;
}

export interface FinetuneDetails {
  base?: string;
  examples?: number;
  steps?: number;
  lora_rank?: number;
  first_loss?: number;
  final_loss?: number;
  losses?: number[];
  train_seconds?: number;
  peak_gpu_mib?: number;
  samples?: FinetuneSample[];
  habit?: string | null;
  habit_rate_base?: number;
  habit_rate_tuned?: number;
}

export interface HereticTrial {
  trial: number;
  scores: Record<string, string>;
}

export interface HereticDetails {
  chosen?: HereticTrial;
  offered?: HereticTrial[];
  baseline?: Record<string, string>;
  trials_run?: number;
}

export interface JobResult {
  step?: string;
  step_about?: string;
  /** Counted from 1. */
  step_index?: number;
  steps?: number;
  error?: string;
  /** The name the finished model was added to the models under. */
  model?: string;
  details?: FinetuneDetails & HereticDetails;
}

export interface LabJob {
  id: string;
  kind: JobKind;
  status: JobStatus;
  /** What was posted to start it. */
  config: Record<string, unknown>;
  pid: number | null;
  log_path: string | null;
  result: JobResult | null;
  created_at: number;
  started_at: number | null;
  finished_at: number | null;
}

export interface JobEntry {
  job: LabJob;
  summary: string[];
}

export interface LabStatus {
  lab_dir: string | null;
  uv: string | null;
  tools: LabTool[];
  converter_ready: boolean;
  converter_hint?: string | null;
  quantize: string | null;
  gpu_free_mib: number | null;
  gpu_total_mib: number | null;
  disk_free_gb: number | null;
  running_job: LabJob | null;
  bases: LabBase[];
  heretic_presets: HereticPreset[];
  heretic_version: string;
}

export interface DatasetReport {
  path: string;
  ok: boolean;
  examples: number;
  problem_count: number;
  problems: { line: number; problem: string }[];
  with_system_prompt: number;
  average_messages: number;
  longest_example_tokens: number;
  total_tokens: number;
  preview: { messages: { role: string; content: string }[] }[];
  advice: string[];
}

export type LogEvent =
  | { event: 'stage'; name: string; about: string }
  | { event: 'loss'; step: number; of: number; loss: number }
  | { event: 'sample'; stage: 'base' | 'tuned'; index: number; prompt: string; reply: string }
  | { event: 'chosen'; trial: number; scores: Record<string, string> };

export interface LogChunk {
  text: string;
  events: LogEvent[];
  next_offset: number;
  size: number;
  status: JobStatus;
}

export interface CompareAnswer {
  model: string;
  label?: string | null;
  reply?: string;
  tokens_per_sec?: number | null;
  error?: string;
}

// --- shared state ---------------------------------------------------------------------------------

export interface LabState {
  status: LabStatus | null;
  error: string | null;
}

export const labStore = createStore<LabState>({ status: null, error: null });

export async function refreshLab(): Promise<void> {
  try {
    const status = await api<LabStatus>('/lab/status');
    labStore.set(() => ({ status, error: null }));
  } catch (error) {
    labStore.set((s) => ({ ...s, error: describeError(error) }));
  }
}

// --- wording --------------------------------------------------------------------------------------

export const KIND_TITLE: Record<JobKind, string> = {
  finetune: 'Fine-tune',
  heretic: 'Modify (Heretic)',
  'setup-finetune': 'Set up fine-tuning',
  'setup-heretic': 'Set up Heretic',
};

export const STATUS_TEXT: Record<JobStatus, string> = {
  queued: 'waiting to start',
  running: 'running',
  succeeded: 'finished',
  failed: 'failed',
  cancelled: 'cancelled',
  interrupted: 'interrupted',
};

export const STATUS_BADGE: Record<JobStatus, string> = {
  queued: 'badge-info',
  running: 'badge-info',
  succeeded: 'badge-ok',
  failed: 'badge-bad',
  cancelled: '',
  interrupted: 'badge-warn',
};

export function isActive(job: LabJob | null | undefined): boolean {
  return Boolean(job && (job.status === 'running' || job.status === 'queued'));
}

/** The base model a job works on, if it has one (setup runs do not). */
export function jobBase(job: LabJob): string | null {
  const base = job.config['base'];
  return typeof base === 'string' && base ? base : null;
}

const MIB = 1024 * 1024;

export function mibBytes(mib: number): number {
  return mib * MIB;
}

/** Kept free for the desktop and other programs when deciding whether a job fits the card. */
const DESKTOP_RESERVE_MIB = 1536;

/**
 * Whether a job that needs `needMib` of GPU memory fits this card at all: the card's total minus
 * about 1.5 GB. (What is free right now is a separate, changing question.)
 */
export function labFit(needMib: number, totalMib: number | null): FitReport | null {
  if (totalMib == null) return null;
  const usable = totalMib - DESKTOP_RESERVE_MIB;
  const fits = needMib <= usable;
  const gbOf = (mib: number) => (mibBytes(mib) / 1e9).toFixed(1);
  return {
    fit: fits ? 'gpu' : 'wont_fit',
    label: fits ? 'fits on GPU' : "won't fit",
    need_gb: Number(gbOf(needMib)),
    usable_vram_gb: Number(gbOf(usable)),
    ctx: 0,
    explanation: `${gbOf(needMib)} GB of GPU memory needed, ${gbOf(usable)} GB usable on this card`,
  };
}

export function duration(ms: number): string {
  const seconds = Math.max(0, Math.round(ms / 1000));
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min ${seconds % 60} s`;
  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/** How to start a job of this kind again with the settings it was started with. */
export function restartRequest(job: LabJob): { path: string; body: unknown } {
  if (job.kind === 'setup-finetune') return { path: '/lab/setup', body: { tool: 'finetune' } };
  if (job.kind === 'setup-heretic') return { path: '/lab/setup', body: { tool: 'heretic' } };
  return { path: job.kind === 'heretic' ? '/lab/heretic' : '/lab/finetune', body: job.config };
}
