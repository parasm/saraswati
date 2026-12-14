import { useEffect, useState, type FormEvent } from 'react';
import { api, describeError } from '../lib/api';
import { appStore, findModel, liveStore, refreshModels, useLive } from '../lib/app';
import { ago, gb, gbNumber, ms, rate, tokens } from '../lib/format';
import { useStore } from '../lib/store';
import type { InstalledModel, Recommended } from '../lib/types';
import { IconAlert, IconDownload, IconEye, IconGauge, IconRefresh, IconStar, IconTools, IconTrash } from '../ui/icons';
import { Banner, ConfirmDialog, ErrorBanner, FitBadge, ModelLabel, Skeleton, toast } from '../ui/primitives';
import { HfProgress, HuggingFaceSection } from './HuggingFace';
import {
  cancelPull,
  clearBench,
  clearHfPull,
  clearPull,
  hfKey,
  hfStore,
  jobsStore,
  startBench,
  startHfPull,
  startPull,
  type BenchJob,
  type PullJob,
} from './jobs';

const ROLES = ['fast', 'daily', 'strong', 'vision', 'finetune-base'];
const CONTEXTS = [8192, 16384, 32768, 65536];

export function ModelsScreen() {
  const models = useStore(appStore, (s) => s.models);
  const error = useStore(appStore, (s) => s.modelsError);
  const loading = useStore(appStore, (s) => s.modelsLoading);
  const jobs = useStore(jobsStore, (s) => s);
  const loadedNow = useStore(liveStore, (s) => s.live?.loaded);
  useLive(6000);

  useEffect(() => {
    void refreshModels();
  }, []);

  const budget = models?.budget;

  return (
    <div className="screen" data-testid="models-screen">
      <div className="screen-inner">
        <header className="screen-head">
          <div>
            <h1 className="screen-title">Models</h1>
            <p className="screen-lead">
              {budget ? (
                <>
                  <span className="num">{gbNumber(budget.vram_budget_gb)}</span> of GPU memory is free for models right
                  now, of <span className="num">{gbNumber(budget.vram_total_gb)}</span> on the card, and{' '}
                  <span className="num">{gbNumber(budget.ram_available_gb)}</span> of system memory is available. The
                  fit badges are worked out from these figures.
                </>
              ) : (
                'Installed models, their defaults, and what fits this machine.'
              )}
            </p>
          </div>
          <button type="button" className="btn" onClick={() => void refreshModels()} disabled={loading}>
            {loading ? <span className="spinner" /> : <IconRefresh small />}
            Refresh
          </button>
        </header>

        {error && <ErrorBanner message={`The model list could not be loaded. ${error}`} onRetry={() => void refreshModels()} />}
        {models && !models.runtime_reachable && (
          <Banner kind="warn">
            Ollama is not answering, so its models are missing from this list. Start it with{' '}
            <code>saraswati runtime start</code> and press Refresh.
          </Banner>
        )}

        <section className="section" aria-labelledby="installed-title">
          <div className="section-head">
            <h2 className="section-title" id="installed-title">
              Installed
            </h2>
            {models && <span className="section-note">{models.installed.length} on this computer</span>}
          </div>
          {!models && !error && <ModelSkeletons />}
          {models && models.installed.length === 0 && (
            <div className="card card-pad empty-card">
              <strong>No models are installed</strong>
              <span>Pull one from the list below, or import a GGUF file you already have.</span>
            </div>
          )}
          <div className="model-list">
            {models?.installed.map((model) => (
              <InstalledCard
                key={model.name}
                model={model}
                loaded={loadedNow ? loadedNow.some((l) => l.name === model.name) : model.loaded}
                bench={jobs.benches[model.name]}
              />
            ))}
          </div>
        </section>

        <section className="section" aria-labelledby="recommended-title">
          <div className="section-head">
            <h2 className="section-title" id="recommended-title">
              Recommended for this machine
            </h2>
            <span className="section-note">Sized at each model's suggested context</span>
          </div>
          {!models && !error && <ModelSkeletons />}
          <div className="rec-list">
            {models?.recommended.map((item) => (
              <RecommendedRow key={item.entry.name} item={item} job={jobs.pulls[item.entry.name]} />
            ))}
          </div>
        </section>

        <HuggingFaceSection />

        <ImportForm />
      </div>
    </div>
  );
}

function ModelSkeletons() {
  return (
    <div className="model-list" aria-busy="true" aria-label="Loading models">
      {[0, 1, 2].map((i) => (
        <div key={i} className="card card-pad stack">
          <Skeleton width="38%" height="1.125rem" />
          <Skeleton width="82%" />
          <Skeleton width="56%" />
        </div>
      ))}
    </div>
  );
}

// --- installed ------------------------------------------------------------------------------------

function InstalledCard({ model, loaded, bench }: { model: InstalledModel; loaded: boolean; bench: BenchJob | undefined }) {
  const [editing, setEditing] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [busy, setBusy] = useState(false);
  const b = model.benchmark;
  const benched = b.tokens_per_sec != null || b.tool_total != null;

  const setDefault = async () => {
    setBusy(true);
    try {
      await api('/models/default', { body: { name: model.name } });
      await refreshModels();
    } catch (error) {
      toast(`Could not set the default model. ${describeError(error)}`, 'bad');
    } finally {
      setBusy(false);
    }
  };

  return (
    <article className="card model-card" data-testid="installed-model" data-model={model.name} tabIndex={-1}>
      <div className="model-card-head">
        <div className="model-card-title">
          <h3 className="mono break">{model.name}</h3>
          <ModelLabel label={model.label} />
          {model.default && (
            <span className="badge badge-accent" data-testid="default-badge">
              <IconStar small /> default
            </span>
          )}
          {model.role && <span className="badge">{model.role}</span>}
        </div>
        <div className="model-card-state">
          <span className="row muted" data-testid="loaded-state">
            <span className={`dot ${loaded ? 'dot-ok' : ''}`} />
            {loaded ? `loaded${model.gpu_percent != null ? `, ${model.gpu_percent}% on GPU` : ''}` : 'not loaded'}
          </span>
          <FitBadge fit={model.fit} />
        </div>
      </div>
      {model.title && <div className="soft">{model.title}</div>}
      {model.caveat && (
        <p className="model-caveat" data-testid="model-caveat">
          <IconAlert small /> {model.caveat}
        </p>
      )}

      <dl className="facts">
        <Fact label="Size" value={gb(model.size_bytes)} />
        <Fact label="Quantisation" value={model.quantization ?? 'unknown'} />
        <Fact label="Parameters" value={model.parameter_size ?? 'unknown'} />
        <Fact
          label="Context"
          value={`${tokens(model.num_ctx)}${model.max_context ? ` of ${tokens(model.max_context)}` : ''}`}
        />
        <Fact label="Thinking" value={model.think == null ? 'model default' : model.think ? 'on' : 'off'} />
        <Fact label="Runs with" value={model.provider} />
      </dl>

      <div className="model-card-notes">
        <span className="row">
          <IconGauge small className="muted" />
          {benched ? (
            <span data-testid="benchmark-summary">
              {b.tokens_per_sec != null && (
                <>
                  <b className="num">{rate(b.tokens_per_sec)}</b> tokens/s
                </>
              )}
              {b.ttft_ms != null && <> · first token {ms(b.ttft_ms)}</>}
              {b.tool_total != null && (
                <>
                  {' '}
                  · tools{' '}
                  <b className="num">
                    {b.tool_passed ?? 0}/{b.tool_total}
                  </b>
                </>
              )}
              {b.num_ctx != null && <> · at {tokens(b.num_ctx)} context</>}
              {b.when != null && <span className="muted"> · {ago(b.when)}</span>}
            </span>
          ) : (
            <span className="muted">Not benchmarked yet</span>
          )}
        </span>
        <span className="muted">{sentenceCase(model.fit.explanation)}.</span>
        <span className="row muted model-card-caps">
          {model.vision && (
            <span className="row">
              <IconEye small /> reads images
            </span>
          )}
          {model.tools && (
            <span className="row">
              <IconTools small /> calls tools
            </span>
          )}
          {model.license && <span>{model.license}</span>}
        </span>
        {model.lab && (
          <span className="muted model-card-lab" data-testid="model-lab">
            {model.lab.kind === 'modified' ? 'Modified' : 'Fine-tuned'} from{' '}
            <span className="mono">{model.lab.base ?? 'an unknown base'}</span>
            {model.lab.licence && <> (base licence: {model.lab.licence})</>}
            {model.lab.method && <>. {model.lab.method}</>}
            {model.lab.preset && <>: {model.lab.preset.toLowerCase()}</>}.
            {model.lab.summary.length > 0 && <> {model.lab.summary.join('; ')}.</>}
          </span>
        )}
      </div>

      {bench && (
        <div className="jobline" data-testid="bench-progress" data-state={bench.state}>
          {bench.state === 'running' && (
            <>
              <div className="row">
                <span className="spinner" />
                <span>Benchmarking: {bench.step.replace(`${model.name}: `, '')}</span>
              </div>
              <div className="progress progress-indeterminate">
                <span />
              </div>
              <span className="hint">
                This loads the model and measures it; a large model takes a few minutes. You can leave this screen.
              </span>
            </>
          )}
          {bench.state === 'done' && (
            <div className="row">
              <span className="grow">Benchmark finished. {bench.result}</span>
              <button type="button" className="btn btn-sm btn-quiet" onClick={() => clearBench(model.name)}>
                Dismiss
              </button>
            </div>
          )}
          {bench.state === 'error' && (
            <ErrorBanner message={`The benchmark did not finish. ${bench.error ?? ''}`} onRetry={() => void startBench(model.name)} />
          )}
        </div>
      )}

      <div className="model-card-actions">
        {!model.default && (
          <button type="button" className="btn btn-sm" onClick={() => void setDefault()} disabled={busy} data-testid="set-default">
            <IconStar small /> Set as default
          </button>
        )}
        <button
          type="button"
          className="btn btn-sm"
          onClick={() => void startBench(model.name)}
          disabled={bench?.state === 'running'}
          data-testid="benchmark-now"
        >
          <IconGauge small /> Benchmark now
        </button>
        <button type="button" className="btn btn-sm" aria-expanded={editing} onClick={() => setEditing((v) => !v)} data-testid="edit-defaults">
          Defaults
        </button>
        <button type="button" className="btn btn-sm btn-quiet model-remove" onClick={() => setRemoving(true)} data-testid="remove-model">
          <IconTrash small /> Remove
        </button>
      </div>

      {editing && <DefaultsEditor model={model} onClose={() => setEditing(false)} />}

      {removing && (
        <ConfirmDialog
          title={`Remove ${model.name}?`}
          confirm="Remove model"
          danger
          onClose={() => setRemoving(false)}
          onConfirm={async () => {
            await api('/models/remove', { body: { name: model.name } });
            await refreshModels();
          }}
        >
          <p>
            {model.provider === 'llamacpp'
              ? 'This removes the registration. The GGUF file itself stays where it is.'
              : `This deletes the model's files (${gb(model.size_bytes)}) from this computer. It can be pulled again later.`}
          </p>
        </ConfirmDialog>
      )}
    </article>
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

function sentenceCase(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1).replace(/\.$/, '');
}

function DefaultsEditor({ model, onClose }: { model: InstalledModel; onClose: () => void }) {
  const [ctx, setCtx] = useState(String(model.num_ctx ?? 8192));
  const [think, setThink] = useState<boolean | null>(model.think);
  const [role, setRole] = useState(model.role ?? '');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const save = async (event: FormEvent) => {
    event.preventDefault();
    const value = Number(ctx);
    if (!Number.isInteger(value) || value < 1024 || value > 1_048_576) {
      setError('Context must be a whole number of tokens between 1,024 and 1,048,576.');
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await api('/models/settings', {
        method: 'PUT',
        body: { name: model.name, num_ctx: value, think, role: role || null },
      });
      await refreshModels();
      onClose();
    } catch (e) {
      setError(describeError(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <form className="defaults" onSubmit={save} data-testid="defaults-editor">
      <div className="defaults-grid">
        <div className="field">
          <label htmlFor={`ctx-${model.name}`}>Context window (tokens)</label>
          <input
            id={`ctx-${model.name}`}
            className="input num"
            inputMode="numeric"
            value={ctx}
            onChange={(event) => setCtx(event.target.value)}
            data-testid="defaults-ctx"
          />
          <div className="row-wrap">
            {CONTEXTS.filter((c) => !model.max_context || c <= model.max_context).map((c) => (
              <button key={c} type="button" className="btn btn-sm btn-quiet" onClick={() => setCtx(String(c))}>
                {tokens(c)}
              </button>
            ))}
          </div>
        </div>
        <div className="field">
          <span className="label" id={`think-${model.name}`}>
            Thinking
          </span>
          <div className="segmented" role="radiogroup" aria-labelledby={`think-${model.name}`}>
            {(
              [
                ['Model default', null],
                ['On', true],
                ['Off', false],
              ] as const
            ).map(([label, value]) => (
              <button key={label} type="button" role="radio" aria-checked={think === value} onClick={() => setThink(value)}>
                {label}
              </button>
            ))}
          </div>
          <span className="hint">
            {model.thinking_optional === false ? 'This model always thinks; the switch has no effect.' : 'Thinking is slower and often better.'}
          </span>
        </div>
        <div className="field">
          <label htmlFor={`role-${model.name}`}>Role</label>
          <select id={`role-${model.name}`} className="select" value={role} onChange={(event) => setRole(event.target.value)}>
            <option value="">None</option>
            {ROLES.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
          <span className="hint">A note for you; it does not change how the model runs.</span>
        </div>
      </div>
      <p className="hint">A larger context needs more GPU memory. The fit badge is recalculated when you save.</p>
      {error && <ErrorBanner message={error} />}
      <div className="row">
        <button type="submit" className="btn btn-primary btn-sm" disabled={saving} data-testid="defaults-save">
          {saving && <span className="spinner" />}
          Save defaults
        </button>
        <button type="button" className="btn btn-sm" onClick={onClose}>
          Cancel
        </button>
      </div>
    </form>
  );
}

// --- recommended ----------------------------------------------------------------------------------

function RecommendedRow({ item, job }: { item: Recommended; job: PullJob | undefined }) {
  const { entry, fit } = item;
  const installedLabel = useStore(appStore, (s) => findModel(s.models, entry.name)?.label);
  const running = job?.state === 'running';
  const share = job?.total && job.completed != null ? Math.min(100, (job.completed / job.total) * 100) : null;
  const viaOllama = entry.provider === 'ollama';
  // llama.cpp entries name the Hugging Face file they come from.
  const hf = !viaOllama && entry.hf_repo && entry.hf_file ? { repo: entry.hf_repo, file: entry.hf_file } : null;
  const hfJobKey = hf ? hfKey(hf.repo, hf.file) : '';
  const hfJob = useStore(hfStore, (s) => (hfJobKey ? s[hfJobKey] : undefined));
  const startHf = () => {
    if (!hf) return;
    clearHfPull(hfJobKey);
    void startHfPull({ repo: hf.repo, file: hf.file, name: entry.name, ctx: entry.default_ctx, provider: 'llamacpp' });
  };

  return (
    <article className="card rec" data-testid="recommended-model" data-model={entry.name}>
      <div className="rec-main">
        <div className="row-wrap">
          <h3>{entry.title}</h3>
          <ModelLabel label={installedLabel} />
          <span className="badge">{entry.role}</span>
          <FitBadge fit={fit} />
          {item.installed && (
            <span className="badge badge-info" data-testid="installed-badge">
              installed
            </span>
          )}
        </div>
        <div className="mono soft break">{entry.name}</div>
        <p className="rec-notes">{entry.notes}</p>
        {entry.caveat && (
          <p className="model-caveat" data-testid="model-caveat">
            <IconAlert small /> {entry.caveat}
          </p>
        )}
        <p className="muted" data-testid="fit-explanation">
          {sentenceCase(fit.explanation)}.
        </p>
        <div className="row-wrap muted rec-meta">
          <span className="num">{(entry.download_gb ?? entry.file_gb).toFixed(1)} GB download</span>
          <span>{entry.quant}</span>
          <span className="num">{tokens(entry.default_ctx)} context</span>
          <span>{entry.license}</span>
          {entry.vision && (
            <span className="row">
              <IconEye small /> images
            </span>
          )}
          {entry.tools && (
            <span className="row">
              <IconTools small /> tools
            </span>
          )}
        </div>
      </div>

      <div className="rec-side">
        {hf ? (
          <div className="stack">
            {hfJob ? (
              <HfProgress job={hfJob} jobKey={hfJobKey} onRetry={startHf} />
            ) : item.installed ? (
              <span className="hint">Already on this computer.</span>
            ) : (
              <button
                type="button"
                className={`btn ${fit.fit === 'wont_fit' ? '' : 'btn-primary'}`}
                onClick={startHf}
                data-testid="hf-recommended-download"
              >
                <IconDownload small />
                Download
              </button>
            )}
            <span className="hint">
              From Hugging Face: <span className="mono break">{hf.repo}</span>. Runs with llama.cpp.
            </span>
          </div>
        ) : !viaOllama ? (
          <p className="hint">This entry runs with llama.cpp but names no file to download. Import its GGUF below.</p>
        ) : running ? (
          <div className="stack" data-testid="pull-progress">
            <div className="row">
              <span className="grow truncate">{sentenceCase(job.status)}</span>
              <span className="num muted">{share != null ? `${share.toFixed(0)}%` : ''}</span>
            </div>
            <div className={`progress${share == null ? ' progress-indeterminate' : ''}`}>
              <span style={share != null ? { width: `${share}%` } : undefined} />
            </div>
            <div className="row">
              <span className="hint grow num">
                {job.total && job.completed != null ? `${gb(job.completed)} of ${gb(job.total)}` : 'Preparing'}
              </span>
              <button type="button" className="btn btn-sm" onClick={() => cancelPull(entry.name)} data-testid="pull-cancel">
                Cancel
              </button>
            </div>
          </div>
        ) : (
          <div className="stack">
            {job?.state === 'error' && <ErrorBanner message={`The download failed. ${job.error ?? ''}`} />}
            {job?.state === 'cancelled' && (
              <p className="hint">Cancelled. What was downloaded is kept, so pulling again resumes.</p>
            )}
            {item.installed ? (
              <span className="hint">Already on this computer.</span>
            ) : (
              <button
                type="button"
                className={`btn ${fit.fit === 'wont_fit' ? '' : 'btn-primary'}`}
                onClick={() => {
                  clearPull(entry.name);
                  void startPull(entry.name);
                }}
                data-testid="pull-model"
              >
                <IconDownload small />
                {job?.state === 'cancelled' || job?.state === 'error' ? 'Pull again' : 'Pull'}
              </button>
            )}
            {!item.installed && fit.fit === 'wont_fit' && (
              <span className="hint">It would download, but it will not run well on this machine.</span>
            )}
          </div>
        )}
      </div>
    </article>
  );
}

// --- import ---------------------------------------------------------------------------------------

function ImportForm() {
  const [path, setPath] = useState('');
  const [name, setName] = useState('');
  const [provider, setProvider] = useState('ollama');
  const [ctx, setCtx] = useState('8192');
  const [label, setLabel] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const context = Number(ctx);
    if (!Number.isInteger(context) || context < 1024) {
      setError('Context must be a whole number of tokens, at least 1,024.');
      return;
    }
    setBusy(true);
    setError(null);
    setDone(null);
    try {
      const body: Record<string, unknown> = { path: path.trim(), name: name.trim(), provider, ctx: context };
      if (label) body['label'] = label;
      const result = await api<{ imported: string }>('/models/import', { body });
      setDone(`${result.imported} was imported and is in the installed list.`);
      setPath('');
      setName('');
      await refreshModels();
    } catch (e) {
      setError(describeError(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="section" aria-labelledby="import-title">
      <div className="section-head">
        <h2 className="section-title" id="import-title">
          Import a GGUF file
        </h2>
        <span className="section-note">For models you downloaded or made yourself</span>
      </div>
      <form className="card card-pad stack" onSubmit={submit} data-testid="import-form">
        <div className="import-grid">
          <div className="field import-path">
            <label htmlFor="import-path">Full path to the .gguf file</label>
            <input
              id="import-path"
              className="input mono"
              value={path}
              spellCheck={false}
              placeholder="C:\models\my-model.Q4_K_M.gguf"
              onChange={(event) => setPath(event.target.value)}
              data-testid="import-path"
            />
          </div>
          <div className="field">
            <label htmlFor="import-name">Name</label>
            <input
              id="import-name"
              className="input mono"
              value={name}
              spellCheck={false}
              placeholder="my-model:q4"
              onChange={(event) => setName(event.target.value)}
              data-testid="import-name"
            />
            <span className="hint">Letters, digits, dashes, underscores, dots and colons.</span>
          </div>
          <div className="field">
            <label htmlFor="import-provider">Runs with</label>
            <select id="import-provider" className="select" value={provider} onChange={(event) => setProvider(event.target.value)}>
              <option value="ollama">Ollama (copies the file into its store)</option>
              <option value="llamacpp">llama-server (uses the file in place)</option>
            </select>
          </div>
          <div className="field">
            <label htmlFor="import-ctx">Context (tokens)</label>
            <input id="import-ctx" className="input num" inputMode="numeric" value={ctx} onChange={(event) => setCtx(event.target.value)} />
          </div>
          <div className="field">
            <label htmlFor="import-label">Label (optional)</label>
            <select id="import-label" className="select" value={label} onChange={(event) => setLabel(event.target.value)} data-testid="import-label">
              <option value="">None</option>
              <option value="modified">modified</option>
              <option value="fine-tuned">fine-tuned</option>
            </select>
            <span className="hint">Shown next to the model's name everywhere.</span>
          </div>
        </div>
        {error && <ErrorBanner message={`The import did not work. ${error}`} />}
        {done && <Banner kind="info">{done}</Banner>}
        <div className="row">
          <button type="submit" className="btn btn-primary" disabled={busy || !path.trim() || !name.trim()} data-testid="import-submit">
            {busy && <span className="spinner" />}
            Import
          </button>
          {busy && <span className="hint">Large files take a while to copy.</span>}
        </div>
      </form>
    </section>
  );
}
