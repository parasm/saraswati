// The Lab: teach a model a habit from examples (fine-tune) or change one of its behaviours
// (Heretic). Jobs run on this computer, one at a time, and keep running when the page is closed.

import { useEffect, useState, type FormEvent, type ReactNode } from 'react';
import { api, describeError } from '../lib/api';
import { navigate } from '../lib/app';
import { ago, gb, tokens } from '../lib/format';
import { useStore } from '../lib/store';
import { IconAlert, IconCheck, IconChevronRight, IconRefresh, IconTrash } from '../ui/icons';
import { Banner, ConfirmDialog, ErrorBanner, FitBadge, Skeleton, SkeletonRows, useLoad } from '../ui/primitives';
import { DeleteJobDialog, JobView } from './JobView';
import {
  KIND_TITLE,
  STATUS_BADGE,
  STATUS_TEXT,
  duration,
  isActive,
  jobBase,
  labFit,
  labStore,
  mibBytes,
  refreshLab,
  type DatasetReport,
  type HereticPreset,
  type JobEntry,
  type LabBase,
  type LabJob,
  type LabStatus,
  type LabTool,
  type LabToolName,
} from './lab';

function sentence(text: string): string {
  const capital = text.charAt(0).toUpperCase() + text.slice(1);
  return /[.!?]$/.test(capital) ? capital : `${capital}.`;
}

export function LabScreen({ jobId }: { jobId: string | null }) {
  const status = useStore(labStore, (s) => s.status);
  const error = useStore(labStore, (s) => s.error);
  const [tab, setTab] = useState<'finetune' | 'heretic'>('finetune');
  const history = useLoad<JobEntry[]>(async () => (await api<{ jobs: JobEntry[] }>('/lab/jobs')).jobs);
  const reloadHistory = history.reload;

  // The status (GPU free, the running job) changes under us: keep it fresh while the Lab is open.
  useEffect(() => {
    void refreshLab();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshLab();
    }, 3000);
    return () => window.clearInterval(timer);
  }, []);

  const runningId = status?.running_job && isActive(status.running_job) ? status.running_job.id : null;
  useEffect(() => {
    void reloadHistory();
  }, [runningId, jobId, reloadHistory]);

  const openJob = (id: string) => navigate('lab', id);
  const started = (job: LabJob) => {
    void refreshLab();
    openJob(job.id);
  };

  return (
    <div className="screen" data-testid="lab-screen">
      <div className="screen-inner lab">
        {jobId ? (
          <JobView id={jobId} onBack={() => navigate('lab', null)} onOpenJob={openJob} />
        ) : (
          <>
            <header className="screen-head">
              <div>
                <h1 className="screen-title">Lab</h1>
                <p className="screen-lead">
                  Teach a model a habit from your own examples, or change one of its behaviours. Everything runs on
                  this computer, one job at a time, and the result is added to your models.
                </p>
              </div>
            </header>

            {error && !status && <ErrorBanner message={`The Lab's status could not be read. ${error}`} onRetry={() => void refreshLab()} />}
            {status?.running_job && isActive(status.running_job) && (
              <RunningBanner job={status.running_job} onOpen={() => openJob(status.running_job!.id)} />
            )}

            <Readiness status={status} onStarted={started} />

            <section className="section" aria-label="Start a job">
              <div className="segmented lab-tabs" role="tablist" aria-label="Kind of job">
                <button type="button" role="tab" aria-selected={tab === 'finetune'} aria-checked={tab === 'finetune'} onClick={() => setTab('finetune')} data-testid="lab-tab-finetune">
                  Fine-tune
                </button>
                <button type="button" role="tab" aria-selected={tab === 'heretic'} aria-checked={tab === 'heretic'} onClick={() => setTab('heretic')} data-testid="lab-tab-heretic">
                  Modify (Heretic)
                </button>
              </div>
              {!status ? (
                <div className="card card-pad">
                  <SkeletonRows rows={6} />
                </div>
              ) : tab === 'finetune' ? (
                <FinetuneForm status={status} onStarted={started} />
              ) : (
                <HereticForm status={status} onStarted={started} />
              )}
            </section>

            <History entries={history.data} error={history.error} onRetry={() => void history.reload()} onOpen={openJob} />
          </>
        )}
      </div>
    </div>
  );
}

function RunningBanner({ job, onOpen }: { job: LabJob; onOpen: () => void }) {
  const result = job.result ?? {};
  return (
    <Banner
      kind="info"
      testId="lab-running"
      actions={
        <button type="button" className="btn btn-sm" onClick={onOpen} data-testid="lab-running-open">
          Open it
        </button>
      }
    >
      <strong>A job is running:</strong> {KIND_TITLE[job.kind].toLowerCase()}
      {jobBase(job) ? ` on ${jobBase(job)}` : ''}
      {result.step_index && result.steps ? `, step ${result.step_index} of ${result.steps}` : ''}
      {result.step_about ? ` (${result.step_about})` : ''}. Only one job runs at a time, and chat waits for the GPU
      until it ends.
    </Banner>
  );
}

/** Why a new job cannot be started right now, or null when it can. */
function blocked(status: LabStatus, tool: LabToolName): string | null {
  if (status.running_job && isActive(status.running_job)) {
    return 'Another job is running. Only one runs at a time; start this when it has finished.';
  }
  const state = status.tools.find((t) => t.tool === tool);
  if (!state?.ready) {
    return tool === 'finetune' ? 'Set up fine-tuning first (above).' : 'Set up Heretic first (above).';
  }
  if (!status.converter_ready) return 'The converter that saves the finished model is not ready.';
  return null;
}

// --- readiness --------------------------------------------------------------------------------------

function Readiness({ status, onStarted }: { status: LabStatus | null; onStarted: (job: LabJob) => void }) {
  const [asking, setAsking] = useState<LabTool | null>(null);
  const running = Boolean(status?.running_job && isActive(status.running_job));

  return (
    <section className="section" aria-labelledby="lab-ready-title" data-testid="lab-readiness">
      <div className="section-head">
        <h2 className="section-title" id="lab-ready-title">
          What is ready
        </h2>
        {status?.lab_dir && (
          <span className="section-note break">
            Lab folder: <span className="mono">{status.lab_dir}</span>
          </span>
        )}
      </div>
      {!status ? (
        <div className="lab-ready">
          {[0, 1, 2, 3].map((i) => (
            <div key={i} className="card card-pad stack">
              <Skeleton width="50%" />
              <Skeleton width="80%" />
            </div>
          ))}
        </div>
      ) : (
        <div className="lab-ready">
          {status.tools.map((tool) => (
            <div key={tool.tool} className="card card-pad lab-ready-item" data-testid={`lab-tool-${tool.tool}`} data-ready={String(tool.ready)}>
              <div className="row-wrap">
                <strong>{tool.tool === 'finetune' ? 'Fine-tuning' : 'Heretic'}</strong>
                <ReadyBadge ready={tool.ready} />
              </div>
              <span className="soft">{tool.about}</span>
              {tool.ready && tool.checked && (
                <span className="hint lab-ready-detail">
                  {[tool.checked.python ? `Python ${tool.checked.python}` : null, tool.checked.torch ? `torch ${tool.checked.torch}` : null]
                    .filter(Boolean)
                    .join(', ')}
                  {tool.checked.gpu ? `. Saw ${tool.checked.gpu}.` : ''}
                </span>
              )}
              {!tool.ready && (
                <>
                  {tool.hint && <span className="hint">{sentence(tool.hint)}</span>}
                  <div>
                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={running}
                      title={running ? 'A job is running; set this up when it has finished' : undefined}
                      onClick={() => setAsking(tool)}
                      data-testid={`lab-setup-${tool.tool}`}
                    >
                      Set up
                    </button>
                  </div>
                </>
              )}
            </div>
          ))}
          <div className="card card-pad lab-ready-item" data-testid="lab-converter" data-ready={String(status.converter_ready)}>
            <div className="row-wrap">
              <strong>Converter</strong>
              <ReadyBadge ready={status.converter_ready} />
            </div>
            <span className="soft">Saves a finished job as one model file (GGUF) that chat can run.</span>
            {!status.converter_ready && (
              <span className="hint">
                {status.converter_hint ?? 'Without it a job can run but its result cannot be added to the models.'}
              </span>
            )}
          </div>
          <div className="card card-pad lab-ready-item" data-testid="lab-gpu">
            <strong>GPU memory free</strong>
            <span className="lab-ready-figure num">
              {status.gpu_free_mib != null ? gb(mibBytes(status.gpu_free_mib)) : 'unknown'}
              {status.gpu_total_mib != null && <span className="tile-sub">of {gb(mibBytes(status.gpu_total_mib))}</span>}
            </span>
            <span className="hint lab-ready-detail">A job needs the amount shown beside each base model to be free when it starts.</span>
          </div>
          <div className="card card-pad lab-ready-item" data-testid="lab-disk">
            <strong>Disk space free</strong>
            <span className="lab-ready-figure num">{status.disk_free_gb != null ? `${status.disk_free_gb.toFixed(0)} GB` : 'unknown'}</span>
            <span className="hint lab-ready-detail">Base models are downloaded once, and each result is another file of a few GB.</span>
          </div>
        </div>
      )}

      {asking && (
        <ConfirmDialog
          title={`Set up ${asking.tool === 'finetune' ? 'fine-tuning' : 'Heretic'}?`}
          confirm="Set up"
          onClose={() => setAsking(null)}
          onConfirm={async () => {
            const started = await api<{ job: LabJob }>('/lab/setup', { body: { tool: asking.tool } });
            onStarted(started.job);
          }}
        >
          <p>
            This creates the Python environment the tool runs in and checks that it can use the GPU. The first time
            it downloads several GB, so it can take a while; it runs as a job you can watch and cancel.
          </p>
          {asking.hint && <p className="hint">{sentence(asking.hint)}</p>}
        </ConfirmDialog>
      )}
    </section>
  );
}

function ReadyBadge({ ready }: { ready: boolean }) {
  return ready ? (
    <span className="badge badge-ok">
      <IconCheck small /> ready
    </span>
  ) : (
    <span className="badge badge-warn">
      <IconAlert small /> not ready
    </span>
  );
}

// --- choosing a base --------------------------------------------------------------------------------

function BasePicker(props: {
  bases: LabBase[];
  value: string;
  onChange: (repo: string) => void;
  need: (base: LabBase) => number;
  status: LabStatus;
  name: string;
}) {
  return (
    <fieldset className="lab-field">
      <legend className="label">Base model</legend>
      <div className="lab-bases" role="radiogroup" aria-label="Base model">
        {props.bases.map((base) => {
          const need = props.need(base);
          const fit = labFit(need, props.status.gpu_total_mib);
          const shortNow = props.status.gpu_free_mib != null && need > props.status.gpu_free_mib;
          const checked = props.value === base.repo;
          return (
            <label key={base.repo} className={`lab-base${checked ? ' lab-base-on' : ''}`} data-testid="lab-base" data-repo={base.repo}>
              <input type="radio" name={props.name} value={base.repo} checked={checked} onChange={() => props.onChange(base.repo)} />
              <span className="lab-base-main">
                <span className="row-wrap">
                  <strong>{base.title}</strong>
                  {fit && <FitBadge fit={fit} />}
                  <span className="badge">{base.licence}</span>
                </span>
                <span className="mono soft break">{base.repo}</span>
                <span className="soft">{base.note}</span>
                <span className="muted num">
                  {base.downloaded ? 'already downloaded' : `${base.download_gb.toFixed(1)} GB download`} · needs{' '}
                  {gb(mibBytes(need))} of GPU memory
                </span>
                {fit?.fit === 'gpu' && shortNow && (
                  <span className="lab-base-warn" data-testid="lab-base-short">
                    Only {gb(mibBytes(props.status.gpu_free_mib ?? 0))} is free right now. Unload models on the Machine
                    screen or close other GPU programs first.
                  </span>
                )}
              </span>
            </label>
          );
        })}
      </div>
    </fieldset>
  );
}

// --- fine-tune --------------------------------------------------------------------------------------

function FinetuneForm({ status, onStarted }: { status: LabStatus; onStarted: (job: LabJob) => void }) {
  const [base, setBase] = useState(status.bases[0]?.repo ?? '');
  const [smoke, setSmoke] = useState(false);
  const [path, setPath] = useState('');
  const [report, setReport] = useState<DatasetReport | null>(null);
  const [checkedPath, setCheckedPath] = useState('');
  const [checking, setChecking] = useState(false);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [preset, setPreset] = useState<'quick' | 'standard'>('quick');
  const [name, setName] = useState('');
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const check = async () => {
    const wanted = path.trim().replace(/^"|"$/g, '');
    if (!wanted) return;
    setChecking(true);
    setCheckError(null);
    setReport(null);
    try {
      setReport(await api<DatasetReport>('/lab/dataset/check', { body: { path: wanted } }));
      setCheckedPath(wanted);
    } catch (e) {
      setCheckError(describeError(e));
    } finally {
      setChecking(false);
    }
  };

  const current = path.trim().replace(/^"|"$/g, '');
  const datasetOk = Boolean(report?.ok) && checkedPath === current;
  const nameOk = !name.trim() || /^[A-Za-z0-9._:-]+$/.test(name.trim());
  const reason =
    blocked(status, 'finetune') ??
    (!smoke && !datasetOk ? 'Check a dataset first, or try it with the built-in example.' : null) ??
    (!nameOk ? 'The name may contain letters, digits, dashes, underscores, dots and colons.' : null);

  const start = async (event: FormEvent) => {
    event.preventDefault();
    if (reason) return;
    setStarting(true);
    setError(null);
    try {
      const body: Record<string, unknown> = { base, preset };
      if (smoke) body['smoke'] = true;
      else body['dataset'] = checkedPath;
      if (name.trim()) body['name'] = name.trim();
      const started = await api<{ job: LabJob }>('/lab/finetune', { body });
      onStarted(started.job);
    } catch (e) {
      setError(describeError(e));
    } finally {
      setStarting(false);
    }
  };

  return (
    <form className="card card-pad stack lab-form" onSubmit={start} data-testid="lab-finetune-form">
      <p className="soft lab-intro">
        Fine-tuning teaches a model from examples of the answers you want. It trains a small add-on (called a LoRA)
        instead of the whole model, merges it in, and saves the result as a new model you can chat with.
      </p>

      <BasePicker bases={status.bases} value={base} onChange={setBase} need={(b) => b.finetune_vram_mib} status={status} name="finetune-base" />

      <fieldset className="lab-field" disabled={smoke}>
        <legend className="label">Your examples</legend>
        <div className="row lab-dataset-row">
          <input
            className="input mono"
            value={path}
            spellCheck={false}
            placeholder="C:\Users\you\saraswati-workspace\examples.jsonl"
            aria-label="Path to the dataset file"
            data-testid="lab-dataset-path"
            onChange={(event) => setPath(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                event.preventDefault();
                void check();
              }
            }}
          />
          <button type="button" className="btn" disabled={!current || checking} onClick={() => void check()} data-testid="lab-dataset-check">
            {checking && <span className="spinner" />}
            Check
          </button>
        </div>
        <span className="hint">
          A JSONL file: one conversation per line, ending with the answer to learn, for example{' '}
          <code className="break">{'{"messages":[{"role":"user","content":"..."},{"role":"assistant","content":"..."}]}'}</code>. It must be in
          a folder Saraswati may read (the workspace, or one added on the Tools screen).
        </span>
        {checkError && <ErrorBanner message={`The file could not be checked. ${checkError}`} />}
        {report && checkedPath !== current && <span className="hint">The path has changed since the check; check it again.</span>}
        {report && checkedPath === current && <DatasetResult report={report} />}
      </fieldset>

      <label className="lab-check" data-testid="lab-smoke-label">
        <input type="checkbox" checked={smoke} onChange={(event) => setSmoke(event.target.checked)} data-testid="lab-smoke" />
        <span>
          <strong>Try it with the built-in example</strong>
          <span className="hint">
            {' '}
            No file needed: 150 made-up conversations that teach the model to end every answer with the same line. It
            takes a few minutes on the smallest model and shows the whole process.
          </span>
        </span>
      </label>

      <fieldset className="lab-field" disabled={smoke}>
        <legend className="label">How much training</legend>
        <div className="lab-options" role="radiogroup" aria-label="How much training">
          <label className={`lab-option${preset === 'quick' ? ' lab-base-on' : ''}`}>
            <input type="radio" name="finetune-preset" checked={preset === 'quick'} onChange={() => setPreset('quick')} data-testid="lab-preset-quick" />
            <span>
              <strong>Quick test</strong>
              <span className="hint"> 60 steps. Enough to see that your file works and which way the answers move.</span>
            </span>
          </label>
          <label className={`lab-option${preset === 'standard' ? ' lab-base-on' : ''}`}>
            <input type="radio" name="finetune-preset" checked={preset === 'standard'} onChange={() => setPreset('standard')} data-testid="lab-preset-standard" />
            <span>
              <strong>Standard</strong>
              <span className="hint"> Three passes over your examples. Takes longer the more examples there are.</span>
            </span>
          </label>
        </div>
        {smoke && <span className="hint">The built-in example uses its own short run.</span>}
      </fieldset>

      <div className="field lab-name">
        <label htmlFor="lab-finetune-name">Name for the new model (optional)</label>
        <input
          id="lab-finetune-name"
          className="input mono"
          value={name}
          spellCheck={false}
          aria-invalid={!nameOk}
          placeholder="my-assistant"
          data-testid="lab-finetune-name"
          onChange={(event) => setName(event.target.value)}
        />
      </div>

      {error && <ErrorBanner message={`The job was not started. ${error}`} />}
      <StartRow reason={reason} starting={starting} label="Start fine-tuning" testId="lab-finetune-start" />
    </form>
  );
}

function StartRow({ reason, starting, label, testId }: { reason: string | null; starting: boolean; label: string; testId: string }) {
  return (
    <div className="row-wrap">
      <button type="submit" className="btn btn-primary" disabled={Boolean(reason) || starting} data-testid={testId}>
        {starting && <span className="spinner" />}
        {label}
      </button>
      {reason && (
        <span className="hint" data-testid={`${testId}-reason`}>
          {reason}
        </span>
      )}
    </div>
  );
}

function DatasetResult({ report }: { report: DatasetReport }) {
  const hidden = report.problem_count - report.problems.length;
  return (
    <div className="lab-dataset" data-testid="lab-dataset-result" data-ok={String(report.ok)}>
      <div className="row-wrap">
        {report.ok ? (
          <span className="badge badge-ok">
            <IconCheck small /> usable
          </span>
        ) : (
          <span className="badge badge-bad">
            <IconAlert small /> needs fixing
          </span>
        )}
        <strong className="num">
          {report.examples.toLocaleString('en-US')} usable {report.examples === 1 ? 'example' : 'examples'}
        </strong>
        {report.problem_count > 0 && (
          <span className="num lab-problem-count">
            {report.problem_count.toLocaleString('en-US')} {report.problem_count === 1 ? 'line has' : 'lines have'} a problem
          </span>
        )}
      </div>
      {report.examples > 0 && (
        <span className="muted num">
          About {tokens(report.total_tokens)} tokens in all; the longest example is about {tokens(report.longest_example_tokens)}.{' '}
          {report.with_system_prompt > 0 ? `${report.with_system_prompt.toLocaleString('en-US')} start with a system prompt. ` : ''}
          {report.average_messages.toFixed(1)} messages per example on average.
        </span>
      )}
      {report.advice.map((line) => (
        <span key={line} className="lab-advice">
          {sentence(line)}
        </span>
      ))}
      {report.problems.length > 0 && (
        <ul className="plain-list lab-problems" data-testid="lab-dataset-problems">
          {report.problems.map((p) => (
            <li key={`${p.line}:${p.problem}`}>
              <span className="num lab-problem-line">Line {p.line}</span>
              <span className="break">{sentence(p.problem)}</span>
            </li>
          ))}
          {hidden > 0 && <li className="muted">and {hidden.toLocaleString('en-US')} more.</li>}
        </ul>
      )}
      {report.preview.length > 0 && (
        <div className="stack lab-preview" data-testid="lab-dataset-preview">
          <span className="label">The first {report.preview.length === 1 ? 'example' : `${report.preview.length} examples`}</span>
          {report.preview.map((example, index) => (
            <div key={index} className="lab-example">
              {example.messages.map((message, i) => (
                <div key={i} className={`lab-example-line lab-role-${message.role}`}>
                  <span className="eyebrow">{message.role}</span>
                  <span className="lab-example-text">{message.content}</span>
                </div>
              ))}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

// --- Heretic ----------------------------------------------------------------------------------------

function trialsHint(trials: number): string {
  if (!Number.isFinite(trials) || trials < 2) return 'At least 2 trials.';
  if (trials > 1000) return 'At most 1,000 trials.';
  return 'More trials find a better result and take longer. 40 trials on the smallest model is tens of minutes; the 4B model takes hours.';
}

function HereticForm({ status, onStarted }: { status: LabStatus; onStarted: (job: LabJob) => void }) {
  // The harmless presets come first; the one that removes refusals is last and asks twice.
  const presets = [...status.heretic_presets].sort((a, b) => Number(b.harmless) - Number(a.harmless));
  const [base, setBase] = useState(status.bases[0]?.repo ?? '');
  const [preset, setPreset] = useState(presets[0]?.id ?? '');
  const [trials, setTrials] = useState('40');
  const [confirming, setConfirming] = useState(false);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const chosen: HereticPreset | undefined = presets.find((p) => p.id === preset);
  const count = Number(trials);
  const trialsOk = Number.isInteger(count) && count >= 2 && count <= 1000;
  const reason = blocked(status, 'heretic') ?? (!trialsOk ? 'Trials must be a whole number from 2 to 1,000.' : null);

  const start = async () => {
    setStarting(true);
    setError(null);
    try {
      const started = await api<{ job: LabJob }>('/lab/heretic', { body: { base, preset, trials: count } });
      onStarted(started.job);
    } catch (e) {
      setError(describeError(e));
      throw e;
    } finally {
      setStarting(false);
    }
  };

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (reason) return;
    if (chosen && !chosen.harmless) setConfirming(true);
    else void start().catch(() => undefined);
  };

  return (
    <form className="card card-pad stack lab-form" onSubmit={submit} data-testid="lab-heretic-form">
      <p className="soft lab-intro" data-testid="lab-heretic-about">
        Heretic is an optimizer that edits a model's weights to change one behaviour. It is not fine-tuning and needs
        no dataset: it tries a number of edits and keeps the best one. It is a separate program (version{' '}
        {status.heretic_version}, under the AGPL licence) that Saraswati runs for you; the result is saved on this PC
        only and never uploaded.
      </p>

      <BasePicker bases={status.bases} value={base} onChange={setBase} need={(b) => b.heretic_vram_mib} status={status} name="heretic-base" />

      <fieldset className="lab-field">
        <legend className="label">What to change</legend>
        <div className="lab-options" role="radiogroup" aria-label="What to change">
          {presets.map((p) => (
            <label key={p.id} className={`lab-option${preset === p.id ? ' lab-base-on' : ''}`} data-testid="lab-heretic-preset" data-preset={p.id}>
              <input type="radio" name="heretic-preset" checked={preset === p.id} onChange={() => setPreset(p.id)} />
              <span>
                <strong>{p.title}</strong>
                <span className="hint"> {p.about}</span>
              </span>
            </label>
          ))}
        </div>
        {chosen && !chosen.harmless && (
          <Banner kind="warn" testId="lab-heretic-warning">
            <strong>This one removes refusals.</strong> {chosen.about}
          </Banner>
        )}
      </fieldset>

      <div className="field lab-name">
        <label htmlFor="lab-heretic-trials">Number of trials</label>
        <input
          id="lab-heretic-trials"
          className="input num"
          inputMode="numeric"
          value={trials}
          aria-invalid={!trialsOk}
          data-testid="lab-heretic-trials"
          onChange={(event) => setTrials(event.target.value)}
        />
        <span className="hint" data-testid="lab-heretic-trials-hint">
          {trialsHint(count)}
        </span>
      </div>

      {error && <ErrorBanner message={`The job was not started. ${error}`} />}
      <StartRow reason={reason} starting={starting} label="Start modifying" testId="lab-heretic-start" />

      {confirming && chosen && (
        <ConfirmDialog title="Remove this model's refusals?" confirm="Start" danger onClose={() => setConfirming(false)} onConfirm={start}>
          <p>{chosen.about}</p>
          <p>The result is labelled "modified" wherever it appears, and stays on this PC.</p>
        </ConfirmDialog>
      )}
    </form>
  );
}

// --- history ----------------------------------------------------------------------------------------

function History(props: { entries: JobEntry[] | null; error: string | null; onRetry: () => void; onOpen: (id: string) => void }) {
  const { entries } = props;
  const [deleting, setDeleting] = useState<LabJob | null>(null);
  return (
    <section className="section" aria-labelledby="lab-history-title" data-testid="lab-history">
      <div className="section-head">
        <h2 className="section-title" id="lab-history-title">
          Jobs
        </h2>
        <button type="button" className="btn btn-sm btn-quiet" onClick={props.onRetry}>
          <IconRefresh small />
          Refresh
        </button>
      </div>
      {props.error && <ErrorBanner message={`The job list could not be loaded. ${props.error}`} onRetry={props.onRetry} />}
      {!entries && !props.error && (
        <div className="card card-pad">
          <SkeletonRows rows={3} />
        </div>
      )}
      {entries && entries.length === 0 && (
        <div className="card card-pad empty-card" data-testid="lab-history-empty">
          <strong>No jobs yet</strong>
          <span>Each run is listed here with its result, newest first, and can be opened again.</span>
        </div>
      )}
      {entries && entries.length > 0 && (
        <ul className="plain-list card lab-history">
          {entries.map(({ job, summary }) => (
            <li key={job.id} className="lab-history-item">
              <button type="button" className="lab-history-row" onClick={() => props.onOpen(job.id)} data-testid="lab-history-row" data-status={job.status}>
                <span className="lab-history-main">
                  <span className="row-wrap">
                    <strong>{KIND_TITLE[job.kind]}</strong>
                    <span className={`badge ${STATUS_BADGE[job.status]}`}>{STATUS_TEXT[job.status]}</span>
                    {jobBase(job) && <span className="mono soft break">{jobBase(job)}</span>}
                  </span>
                  <span className="muted num">
                    {ago(job.created_at)}
                    {job.started_at && job.finished_at ? ` · took ${duration(job.finished_at - job.started_at)}` : ''}
                  </span>
                  <HistoryOutcome job={job} summary={summary} />
                </span>
                <IconChevronRight small className="muted" />
              </button>
              {!isActive(job) && (
                <button
                  type="button"
                  className="btn btn-sm btn-quiet btn-icon lab-history-delete"
                  aria-label={`Delete this ${KIND_TITLE[job.kind].toLowerCase()} job`}
                  title="Delete this job"
                  onClick={() => setDeleting(job)}
                  data-testid="lab-history-delete"
                >
                  <IconTrash small />
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      {deleting && (
        <DeleteJobDialog
          job={deleting}
          onClose={() => setDeleting(null)}
          onDeleted={props.onRetry}
        />
      )}
    </section>
  );
}

function HistoryOutcome({ job, summary }: { job: LabJob; summary: string[] }): ReactNode {
  if (job.status === 'interrupted') {
    return <span className="lab-history-note">The PC restarted or the process was stopped. Open it to start it again.</span>;
  }
  if (job.status === 'failed') return <span className="lab-history-error break">{sentence(job.result?.error ?? 'No reason was recorded')}</span>;
  if (job.status === 'succeeded') {
    return (
      <span className="soft break">
        {job.result?.model ? `Added as ${job.result.model}. ` : ''}
        {summary.map((line) => sentence(line)).join(' ')}
      </span>
    );
  }
  if (isActive(job) && job.result?.step_index && job.result.steps) {
    return (
      <span className="soft">
        Step {job.result.step_index} of {job.result.steps}
        {job.result.step_about ? `: ${job.result.step_about}` : ''}
      </span>
    );
  }
  return null;
}
