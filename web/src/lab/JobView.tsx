// One Lab job: what it is doing now (step, loss, log) and, once it has finished, what came out.

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { DRAFT_ID, changeConversation, setThink } from '../chat/chatStore';
import { api, ApiError, describeError } from '../lib/api';
import { appStore, navigate, refreshModels } from '../lib/app';
import { dateTime, gb, rate } from '../lib/format';
import { useStore } from '../lib/store';
import { IconChevronRight, IconRefresh, IconStop, IconTrash } from '../ui/icons';
import { Banner, ConfirmDialog, ErrorBanner, ModelLabel, SkeletonRows, toast } from '../ui/primitives';
import { LossChart, lossText, type LossPoint } from './LossChart';
import {
  KIND_TITLE,
  STATUS_BADGE,
  STATUS_TEXT,
  duration,
  isActive,
  jobBase,
  labStore,
  mibBytes,
  refreshLab,
  restartRequest,
  type CompareAnswer,
  type FinetuneSample,
  type JobEntry,
  type LabJob,
  type LogChunk,
  type LogEvent,
} from './lab';

/** The log is kept to about this many characters in the page; the file on disk has all of it. */
const LOG_KEEP = 300_000;

interface Live {
  /** Finished lines of the log, as they would stand in a terminal. */
  log: string;
  /** A line that redraws itself in place (a progress bar): only its latest state is kept. */
  bar: string;
  /** The end of the last piece read, when it stopped in the middle of a line. */
  pending: string;
  losses: LossPoint[];
  lossOf: number | null;
  samples: Extract<LogEvent, { event: 'sample' }>[];
  trial: { at: number; of: number } | null;
  size: number;
}

const EMPTY: Live = { log: '', bar: '', pending: '', losses: [], lossOf: null, samples: [], trial: null, size: 0 };

/** How the server marks a structured line in a job's output. */
const EVENT_MARK = '@@saraswati ';

/** Terminal colour codes removed. */
function plain(text: string): string {
  return text.replace(/\u001b\[[0-9;?]*[ -/]*[@-~]/g, '');
}

/**
 * One finished line of raw output, taken apart. A real trainer writes its progress bar with
 * carriage returns and no line end, so a structured line often arrives glued to the end of a bar:
 * `\r 4%|...| 3/80 [...]@@saraswati {"event":"loss",...}`. The server only recognises structured
 * lines that stand alone, so the glued ones are found here.
 */
export function readLine(raw: string): { text: string; redrawn: boolean; event: LogEvent | null } {
  let line = plain(raw);
  let event: LogEvent | null = null;
  const at = line.indexOf(EVENT_MARK);
  if (at !== -1) {
    try {
      event = JSON.parse(line.slice(at + EVENT_MARK.length)) as LogEvent;
      line = line.slice(0, at);
    } catch {
      // Not a whole structured line: leave the text as it is.
    }
  }
  const redrawn = line.includes('\r');
  return { text: line.slice(line.lastIndexOf('\r') + 1).trimEnd(), redrawn, event };
}

/** The log as shown: finished lines, then the progress bar's latest state, then a line in the making. */
export function shownLog(live: Pick<Live, 'log' | 'bar' | 'pending'>): string {
  const making = readLine(live.pending.split(EVENT_MARK)[0] ?? '').text;
  return live.log + (live.bar ? `${live.bar}\n` : '') + making;
}

function absorb(live: Live, chunk: LogChunk): Live {
  let { log, bar, losses, lossOf, samples, trial } = live;
  const take = (event: LogEvent) => {
    if (event.event === 'loss') {
      losses = [...losses.filter((p) => p.step !== event.step), { step: event.step, loss: event.loss }].sort((x, y) => x.step - y.step);
      lossOf = event.of;
    } else if (event.event === 'sample') {
      if (!samples.some((s) => s.stage === event.stage && s.index === event.index)) samples = [...samples, event];
    }
  };
  chunk.events.forEach(take);

  const all = (live.pending + chunk.text).replace(/\r\n/g, '\n');
  const cut = all.lastIndexOf('\n');
  const pending = cut === -1 ? all : all.slice(cut + 1);
  for (const raw of cut === -1 ? [] : all.slice(0, cut).split('\n')) {
    const line = readLine(raw);
    if (line.event) take(line.event);
    const found = /^Running trial (\d+) of (\d+)/.exec(line.text);
    if (found) trial = { at: Number(found[1]), of: Number(found[2]) };
    if (line.redrawn) {
      // The bar's next state replaces the one before it, as it does in a terminal.
      if (line.text) bar = line.text;
    } else if (line.text || !line.event) {
      if (bar) {
        log += `${bar}\n`;
        bar = '';
      }
      log += `${line.text}\n`;
    }
  }
  return { log: log.slice(-LOG_KEEP), bar, pending, losses, lossOf, samples, trial, size: chunk.size };
}

export function JobView({ id, onBack, onOpenJob }: { id: string; onBack: () => void; onOpenJob: (id: string) => void }) {
  const [entry, setEntry] = useState<JobEntry | null>(null);
  const [live, setLive] = useState<Live>(EMPTY);
  const [error, setError] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);
  const [confirmCancel, setConfirmCancel] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [restarting, setRestarting] = useState(false);
  const running = useStore(labStore, (s) => s.status?.running_job ?? null);

  // Once a second while the job runs: its state, and whatever the log has gained since last time.
  useEffect(() => {
    let stopped = false;
    let timer = 0;
    let offset = 0;
    setEntry(null);
    setLive(EMPTY);
    setError(null);
    setMissing(false);
    const tick = async () => {
      try {
        const [next, chunk] = await Promise.all([
          api<JobEntry>(`/lab/jobs/${id}`),
          api<LogChunk>(`/lab/jobs/${id}/log?offset=${offset}`),
        ]);
        if (stopped) return;
        offset = chunk.next_offset;
        setEntry(next);
        setLive((current) => absorb(current, chunk));
        setError(null);
        const more = chunk.next_offset < chunk.size;
        if (isActive(next.job) || more) timer = window.setTimeout(tick, more ? 30 : 1000);
        else void refreshLab();
      } catch (e) {
        if (stopped) return;
        if (e instanceof ApiError && e.status === 404) {
          setMissing(true);
          return;
        }
        setError(describeError(e));
        timer = window.setTimeout(tick, 3000);
      }
    };
    void tick();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [id]);

  const job = entry?.job ?? null;
  const active = isActive(job);

  // A finished job may have added a model: the lists elsewhere should know.
  const status = job?.status;
  useEffect(() => {
    if (status === 'succeeded') void refreshModels();
  }, [status]);

  const cancel = async () => {
    const after = await api<JobEntry>(`/lab/jobs/${id}/cancel`, { method: 'POST', body: {} });
    setEntry(after);
    void refreshLab();
  };

  const restart = async () => {
    if (!job) return;
    setRestarting(true);
    try {
      const request = restartRequest(job);
      const started = await api<{ job: LabJob }>(request.path, { body: request.body });
      void refreshLab();
      onOpenJob(started.job.id);
    } catch (e) {
      toast(`The job was not started. ${describeError(e)}`, 'bad');
    } finally {
      setRestarting(false);
    }
  };

  if (missing) {
    return (
      <div className="stack" data-testid="lab-job-missing">
        <BackLink onBack={onBack} />
        <Banner kind="warn">This job is not in the history any more. It may belong to a different data folder.</Banner>
      </div>
    );
  }
  if (!job) {
    return (
      <div className="stack">
        <BackLink onBack={onBack} />
        {error ? <ErrorBanner message={`The job could not be loaded. ${error}`} /> : <div className="card card-pad"><SkeletonRows rows={5} /></div>}
      </div>
    );
  }

  const result = job.result ?? {};
  const base = jobBase(job);
  const stepShare = result.step_index && result.steps ? Math.min(100, (result.step_index / result.steps) * 100) : null;
  const otherRunning = running && running.id !== job.id && isActive(running);
  const details = result.details ?? {};

  return (
    <div className="stack lab-job" data-testid="lab-job" data-status={job.status} data-kind={job.kind}>
      <BackLink onBack={onBack} />
      <header className="card card-pad lab-job-head">
        <div className="row-wrap">
          <h2 className="section-title">{KIND_TITLE[job.kind]}</h2>
          <span className={`badge ${STATUS_BADGE[job.status]}`} data-testid="lab-job-status">
            {STATUS_TEXT[job.status]}
          </span>
          {base && <span className="mono soft break">{base}</span>}
          <span className="grow" />
          {active && (
            <button type="button" className="btn" onClick={() => setConfirmCancel(true)} data-testid="lab-cancel">
              <IconStop small />
              Cancel
            </button>
          )}
          {!active && (
            <button type="button" className="btn btn-quiet" onClick={() => setConfirmDelete(true)} data-testid="lab-delete">
              <IconTrash small />
              Delete
            </button>
          )}
        </div>
        <div className="row-wrap muted num lab-job-times">
          <span>Started {dateTime(job.started_at ?? job.created_at)}</span>
          {job.started_at && (
            <Elapsed from={job.started_at} to={job.finished_at} active={active} />
          )}
        </div>

        {(active || stepShare != null) && job.status !== 'succeeded' && (
          <div className="lab-step" data-testid="lab-step">
            <div className="row">
              <strong className="num">
                {result.step_index && result.steps ? `Step ${result.step_index} of ${result.steps}` : job.status === 'queued' ? 'Waiting to start' : 'Starting'}
              </strong>
              <span className="grow soft">{result.step_about ?? ''}</span>
            </div>
            <div className={`progress${active && stepShare == null ? ' progress-indeterminate' : ''}`}>
              <span style={stepShare != null ? { width: `${stepShare}%` } : undefined} />
            </div>
          </div>
        )}

        {job.kind === 'heretic' && live.trial && job.status !== 'succeeded' && (
          <div className="lab-step" data-testid="lab-trial">
            <div className="row">
              <strong className="num">
                Trial {live.trial.at} of {live.trial.of}
              </strong>
              <span className="grow soft">Each trial tries one set of changes and measures the result.</span>
            </div>
            <div className="progress">
              <span style={{ width: `${Math.min(100, (live.trial.at / live.trial.of) * 100)}%` }} />
            </div>
          </div>
        )}

        {job.status === 'interrupted' && (
          <Banner
            kind="warn"
            testId="lab-interrupted"
            actions={
              <button
                type="button"
                className="btn btn-sm"
                disabled={restarting || Boolean(otherRunning)}
                onClick={() => void restart()}
                data-testid="lab-restart"
                title={otherRunning ? 'Another job is running; only one runs at a time' : undefined}
              >
                {restarting ? <span className="spinner" /> : <IconRefresh small />}
                Start it again with the same settings
              </button>
            }
          >
            <strong>This job was interrupted.</strong> The PC restarted or the job's process was stopped before it
            finished, so there is no result.{otherRunning ? ' Another job is running now; it can be started again when that one ends.' : ''}
          </Banner>
        )}
        {job.status === 'failed' && (
          <Banner kind="bad" testId="lab-failed">
            <strong>The job failed.</strong> {failure(result.error)} The last lines of the log below usually say
            more.
          </Banner>
        )}
        {job.status === 'cancelled' && <Banner kind="info">You cancelled this job. Nothing was added to the models.</Banner>}
        {error && <ErrorBanner message={`The view could not be refreshed. ${error}`} />}
      </header>

      {job.kind === 'finetune' && (active || live.losses.length > 0 || (details.losses?.length ?? 0) > 0) && (
        <section className="card card-pad" aria-label="Training loss">
          <div className="eyebrow">Training loss</div>
          <LossChart
            points={live.losses.length ? live.losses : (details.losses ?? []).map((loss, i) => ({ step: i + 1, loss }))}
            totalSteps={live.lossOf ?? details.steps ?? null}
          />
        </section>
      )}

      {job.status === 'succeeded' && job.kind === 'finetune' && (
        <FinetuneResult job={job} samples={details.samples ?? pairSamples(live.samples)} busy={Boolean(running && isActive(running))} />
      )}
      {job.status === 'succeeded' && job.kind === 'heretic' && <HereticResult job={job} />}
      {job.status === 'succeeded' && (job.kind === 'setup-finetune' || job.kind === 'setup-heretic') && (
        <Banner kind="info" testId="lab-setup-done">
          The environment is ready, and its GPU check passed.
        </Banner>
      )}

      <LogPanel text={shownLog(live)} active={active} path={job.log_path} />

      {confirmDelete && <DeleteJobDialog job={job} onClose={() => setConfirmDelete(false)} onDeleted={onBack} />}
      {confirmCancel && (
        <ConfirmDialog
          title="Cancel this job?"
          confirm="Cancel the job"
          danger
          onClose={() => setConfirmCancel(false)}
          onConfirm={cancel}
        >
          <p>It stops now, and what it has done so far is thrown away. Nothing is added to the models.</p>
        </ConfirmDialog>
      )}
    </div>
  );
}

/** Forgets a finished job. Its log and leftover files go; a model it made stays. */
export function DeleteJobDialog({ job, onClose, onDeleted }: { job: LabJob; onClose: () => void; onDeleted: () => void }) {
  return (
    <ConfirmDialog
      title="Delete this job?"
      confirm="Delete the job"
      danger
      onClose={onClose}
      onConfirm={async () => {
        await api(`/lab/jobs/${job.id}`, { method: 'DELETE' });
        onDeleted();
      }}
    >
      <p>
        This removes the job from the list, with its log and leftover files.
        {job.result?.model ? ` The model it made, ${job.result.model}, stays in your models.` : ' A model it made stays in your models.'}
      </p>
    </ConfirmDialog>
  );
}

/** The recorded reason as a sentence. */
function failure(error: string | undefined): string {
  const text = (error ?? 'No reason was recorded').trim();
  const capital = text.charAt(0).toUpperCase() + text.slice(1);
  return /[.!?]$/.test(capital) ? capital : `${capital}.`;
}

function BackLink({ onBack }: { onBack: () => void }) {
  return (
    <div>
      <button type="button" className="btn btn-sm btn-quiet" onClick={onBack} data-testid="lab-back">
        <IconChevronRight small className="lab-back-icon" />
        Back to the Lab
      </button>
    </div>
  );
}

function Elapsed({ from, to, active }: { from: number; to: number | null; active: boolean }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [active]);
  const end = to ?? (active ? now : null);
  if (end == null) return null;
  return <span data-testid="lab-duration">{active ? 'running for' : 'took'} {duration(end - from)}</span>;
}

/** Before/after answers rebuilt from the log's sample events, when the result does not carry them. */
function pairSamples(events: Extract<LogEvent, { event: 'sample' }>[]): FinetuneSample[] {
  const byIndex = new Map<number, FinetuneSample>();
  for (const event of events) {
    const row = byIndex.get(event.index) ?? { prompt: event.prompt, base: '', tuned: '' };
    if (event.stage === 'base') row.base = event.reply;
    else row.tuned = event.reply;
    byIndex.set(event.index, row);
  }
  return [...byIndex.entries()].sort((a, b) => a[0] - b[0]).map(([, row]) => row).filter((row) => row.base && row.tuned);
}

// --- the log ----------------------------------------------------------------------------------------

function LogPanel({ text, active, path }: { text: string; active: boolean; path: string | null }) {
  const [following, setFollowing] = useState(true);
  const box = useRef<HTMLPreElement>(null);

  useLayoutEffect(() => {
    if (following && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [text, following]);

  return (
    <section className="card lab-log" aria-label="Log">
      <div className="lab-log-head">
        <div className="eyebrow">Log</div>
        <span className="grow" />
        <button
          type="button"
          className="btn btn-sm"
          aria-pressed={!following}
          onClick={() => setFollowing((v) => !v)}
          data-testid="lab-log-follow"
        >
          {following ? 'Pause' : 'Follow the end'}
        </button>
      </div>
      <pre
        ref={box}
        className="lab-log-text"
        tabIndex={0}
        data-testid="lab-log"
        data-following={String(following)}
        onWheel={(event) => {
          // Scrolling up to read is the same as pressing Pause.
          if (event.deltaY < 0 && following) setFollowing(false);
        }}
      >
        {text || (active ? 'Waiting for the first lines.' : 'The log is empty.')}
      </pre>
      {path && (
        <div className="lab-log-foot hint">
          Full log: <span className="mono break">{path}</span>
        </div>
      )}
    </section>
  );
}

// --- what a fine-tune produced ----------------------------------------------------------------------

/**
 * Starts a new chat with the model a job made. A model trained with thinking switched off is
 * opened with thinking off too: left to think, it puts its whole answer into its thoughts and
 * the reply comes out empty.
 */
function openInChat(model: string, thinkingOff: boolean): void {
  void changeConversation(DRAFT_ID, { model });
  if (thinkingOff) setThink(DRAFT_ID, false);
  navigate('chat', null);
}

function AddedModel({ model, label, thinkingOff = false }: { model: string; label: string; thinkingOff?: boolean }) {
  return (
    <div className="lab-added" data-testid="lab-added">
      <div className="grow">
        <span className="soft">Added to models as </span>
        <strong className="mono break">{model}</strong> <ModelLabel label={label} />
      </div>
      <button type="button" className="btn btn-primary" onClick={() => openInChat(model, thinkingOff)} data-testid="lab-open-chat">
        Open in chat
      </button>
    </div>
  );
}

function percentOf(rate01: number): string {
  return `${Math.round(rate01 * 100)}%`;
}

function FinetuneResult({ job, samples, busy }: { job: LabJob; samples: FinetuneSample[]; busy: boolean }) {
  const details = job.result?.details ?? {};
  const model = job.result?.model ?? null;
  const [all, setAll] = useState(false);
  const shown = all ? samples : samples.slice(0, 3);

  return (
    <section className="card card-pad stack" aria-label="Result" data-testid="lab-finetune-result">
      <div className="eyebrow">Result</div>
      {model ? (
        <AddedModel model={model} label="fine-tuned" thinkingOff={job.config['enable_thinking'] === false} />
      ) : (
        <Banner kind="warn">The run finished, but it did not report a model name.</Banner>
      )}

      <dl className="facts lab-facts">
        {details.examples != null && <Fact label="Examples" value={details.examples.toLocaleString('en-US')} />}
        {details.steps != null && <Fact label="Steps" value={String(details.steps)} />}
        {details.first_loss != null && details.final_loss != null && (
          <Fact label="Loss" value={`${lossText(details.first_loss)} to ${lossText(details.final_loss)}`} />
        )}
        {details.train_seconds != null && <Fact label="Training time" value={duration(details.train_seconds * 1000)} />}
        {details.peak_gpu_mib != null && <Fact label="Peak GPU memory" value={gb(mibBytes(details.peak_gpu_mib))} />}
        {details.lora_rank != null && <Fact label="Add-on size (LoRA rank)" value={String(details.lora_rank)} />}
      </dl>
      <p className="hint">
        LoRA trains a small add-on instead of the whole model; a higher rank is a larger add-on. The add-on is merged
        into the model and saved as one file.
      </p>

      {details.habit && details.habit_rate_base != null && details.habit_rate_tuned != null && (
        <div className="lab-habit" data-testid="lab-habit">
          <div className="label">
            Answers that end with <span className="mono">"{details.habit}"</span>
          </div>
          <div className="lab-habit-rows">
            <span>Before</span>
            <div className="meter" role="img" aria-label={`Before: ${percentOf(details.habit_rate_base)}`}>
              <span style={{ width: `${details.habit_rate_base * 100}%` }} />
            </div>
            <b className="num">{percentOf(details.habit_rate_base)}</b>
            <span>After</span>
            <div className="meter" role="img" aria-label={`After: ${percentOf(details.habit_rate_tuned)}`}>
              <span className="accent" style={{ width: `${details.habit_rate_tuned * 100}%` }} />
            </div>
            <b className="num">{percentOf(details.habit_rate_tuned)}</b>
          </div>
        </div>
      )}

      {samples.length > 0 && (
        <div className="stack" data-testid="lab-samples">
          <div className="label">The same prompts, before and after</div>
          {shown.map((sample, index) => (
            <div key={index} className="lab-sample" data-testid="lab-sample">
              <div className="lab-sample-prompt">{sample.prompt}</div>
              <div className="lab-sample-pair">
                <div>
                  <div className="eyebrow">Before (base model)</div>
                  <p className="lab-reply">{sample.base}</p>
                </div>
                <div>
                  <div className="eyebrow">After (fine-tuned)</div>
                  <p className="lab-reply">{sample.tuned}</p>
                </div>
              </div>
            </div>
          ))}
          {samples.length > 3 && (
            <div>
              <button type="button" className="btn btn-sm" onClick={() => setAll((v) => !v)} data-testid="lab-samples-all">
                {all ? 'Show fewer' : `Show all ${samples.length}`}
              </button>
            </div>
          )}
        </div>
      )}

      {model && <Compare tuned={model} busy={busy} />}
    </section>
  );
}

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className="fact">
      <dt>{label}</dt>
      <dd className="num">{value}</dd>
    </div>
  );
}

function Compare({ tuned, busy }: { tuned: string; busy: boolean }) {
  const models = useStore(appStore, (s) => s.models);
  const others = (models?.installed ?? []).filter((m) => m.name !== tuned);
  const [prompt, setPrompt] = useState('');
  const [other, setOther] = useState('');
  const [state, setState] = useState<'idle' | 'asking'>('idle');
  const [answers, setAnswers] = useState<CompareAnswer[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const chosen = other || others[0]?.name || '';

  const ask = useCallback(async () => {
    setState('asking');
    setError(null);
    try {
      const result = await api<{ answers: CompareAnswer[] }>('/lab/compare', {
        body: { prompt: prompt.trim(), models: [tuned, chosen] },
      });
      setAnswers(result.answers);
    } catch (e) {
      setError(describeError(e));
    } finally {
      setState('idle');
    }
  }, [prompt, tuned, chosen]);

  return (
    <form
      className="lab-compare stack"
      data-testid="lab-compare"
      onSubmit={(event) => {
        event.preventDefault();
        void ask();
      }}
    >
      <div className="label">Compare on your own prompt</div>
      <textarea
        className="textarea"
        rows={2}
        maxLength={4000}
        value={prompt}
        placeholder="Ask both models the same thing"
        aria-label="Prompt for both models"
        data-testid="lab-compare-prompt"
        onChange={(event) => setPrompt(event.target.value)}
      />
      <div className="row-wrap">
        <label className="row" style={{ gap: '0.5rem' }}>
          <span className="hint">Against</span>
          <select className="select lab-compare-select" value={chosen} onChange={(event) => setOther(event.target.value)} data-testid="lab-compare-model">
            {others.length === 0 && <option value="">No other model is installed</option>}
            {others.map((m) => (
              <option key={m.name} value={m.name}>
                {m.name}
                {m.label ? ` (${m.label})` : ''}
              </option>
            ))}
          </select>
        </label>
        <button type="submit" className="btn" disabled={!prompt.trim() || !chosen || state === 'asking' || busy} data-testid="lab-compare-go">
          {state === 'asking' && <span className="spinner" />}
          Compare
        </button>
        <span className="hint">
          {busy
            ? 'A job is using the GPU; compare when it has finished.'
            : 'The models answer one after the other, so this takes up to half a minute.'}
        </span>
      </div>
      {error && <ErrorBanner message={`The comparison did not work. ${error}`} onRetry={() => void ask()} />}
      {answers && (
        <div className="lab-sample-pair" data-testid="lab-compare-answers">
          {answers.map((answer) => (
            <div key={answer.model}>
              <div className="row-wrap">
                <span className="mono break">{answer.model}</span>
                <ModelLabel label={answer.label} />
                {answer.tokens_per_sec != null && <span className="muted num">{rate(answer.tokens_per_sec)} tokens/s</span>}
              </div>
              {answer.error ? <p className="lab-reply lab-reply-error">{answer.error}</p> : <p className="lab-reply">{answer.reply}</p>}
            </div>
          ))}
        </div>
      )}
    </form>
  );
}

// --- what a Heretic run produced --------------------------------------------------------------------

function HereticResult({ job }: { job: LabJob }) {
  const details = job.result?.details ?? {};
  const model = job.result?.model ?? null;
  const chosen = details.chosen;
  const baseline = details.baseline ?? {};
  const names = Object.keys(chosen?.scores ?? {});
  return (
    <section className="card card-pad stack" aria-label="Result" data-testid="lab-heretic-result">
      <div className="eyebrow">Result</div>
      {model ? <AddedModel model={model} label="modified" /> : <Banner kind="warn">The run finished, but it did not report a model name.</Banner>}
      {chosen && names.length > 0 ? (
        <>
          <p className="soft">
            {details.trials_run != null ? `${details.trials_run} ${details.trials_run === 1 ? 'trial was' : 'trials were'} run, and ` : ''}
            trial {chosen.trial} was chosen. These are the figures Heretic reported for it, next to the unchanged model.
          </p>
          <div className="table-scroll" data-testid="lab-scores">
            <table className="table">
              <thead>
                <tr>
                  <th>Measure</th>
                  <th>Before (unchanged model)</th>
                  <th>After (trial {chosen.trial})</th>
                </tr>
              </thead>
              <tbody>
                {names.map((name) => (
                  <tr key={name}>
                    <td>{name}</td>
                    <td className="num">{baseline[name] ?? <span className="muted">not reported</span>}</td>
                    <td className="num">
                      <strong>{chosen.scores[name]}</strong>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      ) : (
        <p className="hint">The run did not report scores for the chosen trial.</p>
      )}
      <p className="hint">The modified model is saved on this PC only. Nothing was uploaded.</p>
    </section>
  );
}
