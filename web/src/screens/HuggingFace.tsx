// "From Hugging Face" on the Models screen: search GGUF repositories, look at their files, and
// download one as a model. Download only: nothing is ever sent to Hugging Face but the search
// text and the file requests.

import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { api, ApiError, describeError } from '../lib/api';
import { navigate } from '../lib/app';
import { compact, eta, gb, speed, tokens } from '../lib/format';
import { useStore } from '../lib/store';
import type { HfFileRow, HfFilesResponse, HfModel, HfSearchResponse } from '../lib/types';
import { IconChevronRight, IconDownload, IconLock, IconSearch, IconX } from '../ui/icons';
import { Banner, ErrorBanner, FitBadge, SkeletonRows } from '../ui/primitives';
import { cancelHfPull, clearHfPull, hfKey, hfStore, startHfPull, type HfJob, type HfRequest } from './jobs';

/** The model name the server would choose for a file: the file name, lower case, made safe. */
export function nameFromFile(path: string): string {
  const stem = (path.split('/').pop() ?? path).replace(/\.gguf$/i, '');
  return stem.toLowerCase().replace(/[^a-z0-9._-]/g, '-');
}

/** Scrolls the installed card of `name` into view and marks it for a moment. */
export function showInstalled(name: string): void {
  const card = document.querySelector<HTMLElement>(`[data-testid="installed-model"][data-model="${CSS.escape(name)}"]`);
  if (!card) return;
  card.scrollIntoView({ behavior: 'smooth', block: 'center' });
  card.classList.add('model-card-flash');
  card.focus({ preventScroll: true });
  window.setTimeout(() => card.classList.remove('model-card-flash'), 2400);
}

function sentence(text: string): string {
  const capital = text.charAt(0).toUpperCase() + text.slice(1);
  return /[.!?]$/.test(capital) ? capital : `${capital}.`;
}

// --- a download in progress, or its outcome -------------------------------------------------------

export function HfProgress({ job, jobKey, onRetry }: { job: HfJob; jobKey: string; onRetry: () => void }) {
  if (job.state === 'running') {
    const share = job.total > 0 ? Math.min(100, (job.completed / job.total) * 100) : null;
    const checking = /sha-?256/i.test(job.status);
    const label = checking
      ? 'Checking the SHA-256 of the file'
      : job.status === 'already downloaded'
        ? 'Already downloaded; registering the model'
        : job.status === 'done'
          ? 'Registering the model'
          : job.status === 'starting'
            ? 'Starting'
            : 'Downloading';
    return (
      <div className="hf-progress" data-testid="hf-progress" data-status={job.status}>
        <div className="row">
          <span className="grow truncate">{label}</span>
          <span className="num muted">{share != null ? `${share.toFixed(0)}%` : ''}</span>
        </div>
        <div className={`progress${share == null || checking ? ' progress-indeterminate' : ''}`}>
          <span style={share != null && !checking ? { width: `${share}%` } : undefined} />
        </div>
        <div className="row">
          <span className="hint grow num">
            {job.total > 0 ? `${gb(job.completed)} of ${gb(job.total)}` : 'Preparing'}
            {!checking && speed(job.bytesPerSec) ? ` · ${speed(job.bytesPerSec)}` : ''}
            {!checking && eta(job.total - job.completed, job.bytesPerSec) ? ` · ${eta(job.total - job.completed, job.bytesPerSec)}` : ''}
          </span>
          <button type="button" className="btn btn-sm" onClick={() => cancelHfPull(jobKey)} data-testid="hf-cancel">
            Cancel
          </button>
        </div>
      </div>
    );
  }
  if (job.state === 'done') {
    return (
      <div className="hf-progress" data-testid="hf-done">
        <div className="row-wrap">
          <span className="badge badge-ok">installed</span>
          <span className="grow">
            Registered as <strong className="mono">{job.name}</strong>.
          </span>
          {job.name && (
            <button type="button" className="linklike" onClick={() => showInstalled(job.name!)} data-testid="hf-show-installed">
              Show it in the installed list
            </button>
          )}
          <button type="button" className="btn btn-sm btn-quiet" onClick={() => clearHfPull(jobKey)}>
            Dismiss
          </button>
        </div>
      </div>
    );
  }
  if (job.state === 'cancelled') {
    return (
      <div className="hf-progress" data-testid="hf-cancelled">
        <div className="row-wrap">
          <span className="grow hint">Cancelled. The part that arrived is kept, so downloading again resumes from there.</span>
          <button type="button" className="btn btn-sm" onClick={onRetry}>
            Resume
          </button>
          <button type="button" className="btn btn-sm btn-quiet" onClick={() => clearHfPull(jobKey)}>
            Dismiss
          </button>
        </div>
      </div>
    );
  }
  return (
    <div className="hf-progress" data-testid="hf-error">
      <Banner
        kind="bad"
        actions={
          <>
            {job.needsToken && (
              <button type="button" className="btn btn-sm" onClick={() => navigate('settings')}>
                Open Settings
              </button>
            )}
            <button type="button" className="btn btn-sm" onClick={onRetry}>
              Try again
            </button>
            <button type="button" className="btn btn-sm btn-quiet" onClick={() => clearHfPull(jobKey)}>
              Dismiss
            </button>
          </>
        }
      >
        <strong>The download did not finish.</strong> {sentence(job.error ?? 'No reason was given')}
        {job.needsToken ? ' The token is saved in Settings, under Hugging Face.' : ''}
      </Banner>
    </div>
  );
}

// --- the section ------------------------------------------------------------------------------------

export function HuggingFaceSection() {
  const [query, setQuery] = useState('');
  const [asked, setAsked] = useState('');
  const askedRef = useRef('');
  const [results, setResults] = useState<HfModel[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const request = useRef(0);

  const search = async (text: string) => {
    const term = text.trim();
    const id = ++request.current;
    setAsked(term);
    askedRef.current = term;
    if (!term) {
      setResults(null);
      setError(null);
      setLoading(false);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const found = await api<HfSearchResponse>(`/hf/search?q=${encodeURIComponent(term)}&limit=20`);
      if (id !== request.current) return;
      setResults(found.models);
      // Keep a repository open if it is still in the list.
      setOpen((current) => (current && found.models.some((m) => m.id === current) ? current : null));
    } catch (e) {
      if (id !== request.current) return;
      setError(describeError(e));
    } finally {
      if (id === request.current) setLoading(false);
    }
  };

  // Typing waits a moment before asking; Enter asks at once (see the form below).
  const searchRef = useRef(search);
  searchRef.current = search;
  useEffect(() => {
    // Nothing to do when Enter has already searched for exactly this.
    if (query.trim() === askedRef.current) return;
    const timer = window.setTimeout(() => {
      // Enter may have searched for this in the meantime.
      if (query.trim() !== askedRef.current) void searchRef.current(query);
    }, 450);
    return () => window.clearTimeout(timer);
  }, [query]);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    void search(query);
  };

  return (
    <section className="section" aria-labelledby="hf-title" data-testid="hf-section">
      <div className="section-head">
        <h2 className="section-title" id="hf-title">
          From Hugging Face
        </h2>
        <span className="section-note">Download only. Nothing is ever uploaded.</span>
      </div>
      <form className="searchbox hf-search" role="search" onSubmit={submit}>
        <IconSearch small />
        <input
          type="search"
          className="input"
          placeholder="Search GGUF repositories, for example: qwen3.5 2b"
          aria-label="Search Hugging Face for GGUF repositories"
          value={query}
          data-testid="hf-search"
          onChange={(event) => setQuery(event.target.value)}
        />
        {query && (
          <button type="button" className="searchbox-clear" aria-label="Clear the search" onClick={() => setQuery('')}>
            <IconX small />
          </button>
        )}
      </form>

      {error && <ErrorBanner message={`The search did not work. ${error}`} onRetry={() => void search(query)} />}
      {loading && !results && (
        <div className="card card-pad">
          <SkeletonRows rows={4} />
        </div>
      )}
      {!asked && !loading && !error && (
        <div className="card card-pad empty-card">
          <strong>Find a model to download</strong>
          <span>
            Results are repositories that hold GGUF files, the most downloaded first. Open one to see its files and
            which of them fit this machine. Public models need no account.
          </span>
        </div>
      )}
      {asked && results && results.length === 0 && !loading && (
        <div className="card card-pad empty-card" data-testid="hf-empty">
          <strong>No GGUF repository matches "{asked}"</strong>
          <span>Try fewer words, or the model family and size, such as "gemma 12b".</span>
        </div>
      )}
      {results && results.length > 0 && (
        <div className={`card hf-results${loading ? ' hf-results-loading' : ''}`} data-testid="hf-results" aria-busy={loading}>
          {results.map((model) => (
            <Repository
              key={model.id}
              model={model}
              open={open === model.id}
              onToggle={() => setOpen(open === model.id ? null : model.id)}
            />
          ))}
        </div>
      )}
    </section>
  );
}

// --- one repository ---------------------------------------------------------------------------------

function Repository({ model, open, onToggle }: { model: HfModel; open: boolean; onToggle: () => void }) {
  return (
    <div className={`hf-repo${open ? ' hf-repo-open' : ''}`} data-testid="hf-repo" data-repo={model.id}>
      <button type="button" className="hf-repo-head" aria-expanded={open} onClick={onToggle}>
        <IconChevronRight small className={`toolcard-chevron${open ? ' open' : ''}`} />
        <span className="mono break hf-repo-id">{model.id}</span>
        {model.gated && (
          <span className="badge badge-warn" data-testid="hf-gated">
            <IconLock small /> gated
          </span>
        )}
        {model.license && <span className="badge">{model.license}</span>}
        <span className="grow" />
        <span className="hf-repo-counts num muted">
          <span title="Downloads">{compact(model.downloads)} downloads</span>
          <span title="Likes">{compact(model.likes)} likes</span>
        </span>
      </button>
      {open && <RepositoryFiles repo={model.id} />}
    </div>
  );
}

function RepositoryFiles({ repo }: { repo: string }) {
  const [data, setData] = useState<HfFilesResponse | null>(null);
  const [error, setError] = useState<{ message: string; needsToken: boolean } | null>(null);
  const [form, setForm] = useState<string | null>(null);
  const jobs = useStore(hfStore, (s) => s);

  const load = useCallback(() => {
    setError(null);
    api<HfFilesResponse>(`/hf/files?repo=${encodeURIComponent(repo)}`)
      .then(setData)
      .catch((e: unknown) =>
        setError({ message: describeError(e), needsToken: e instanceof ApiError && e.status === 403 }),
      );
  }, [repo]);
  useEffect(load, [load]);

  // A finished download changes which files are marked as downloaded.
  const finished = Object.values(jobs).filter((j) => j.repo === repo && j.state === 'done').length;
  const seen = useRef(0);
  useEffect(() => {
    if (finished > seen.current) load();
    seen.current = finished;
  }, [finished, load]);

  if (error) {
    return (
      <div className="hf-files">
        <Banner
          kind="bad"
          testId="hf-files-error"
          actions={
            <>
              {error.needsToken && (
                <button type="button" className="btn btn-sm" onClick={() => navigate('settings')}>
                  Open Settings
                </button>
              )}
              <button type="button" className="btn btn-sm" onClick={load}>
                Try again
              </button>
            </>
          }
        >
          <strong>The files could not be listed.</strong> {sentence(error.message)}
          {error.needsToken ? ' The token is saved in Settings, under Hugging Face.' : ''}
        </Banner>
      </div>
    );
  }
  if (!data) {
    return (
      <div className="hf-files">
        <SkeletonRows rows={4} />
      </div>
    );
  }

  const models = data.files.filter((f) => !f.file.is_projector && !f.file.split_part);
  const others = data.files.filter((f) => f.file.is_projector || f.file.split_part);

  return (
    <div className="hf-files" data-testid="hf-files">
      <dl className="hf-facts">
        <div>
          <dt>Licence</dt>
          <dd data-testid="hf-license">{data.model.license ?? 'not stated'}</dd>
        </div>
        <div>
          <dt>Declared context</dt>
          <dd className="num" data-testid="hf-context">
            {data.model.context_length ? `${tokens(data.model.context_length)} tokens` : 'not stated'}
          </dd>
        </div>
        <div>
          <dt>Kind</dt>
          <dd>{data.model.pipeline_tag ?? 'not stated'}</dd>
        </div>
        <div>
          <dt>Updated</dt>
          <dd className="num">{data.model.last_modified ? data.model.last_modified.slice(0, 10) : 'unknown'}</dd>
        </div>
      </dl>
      {data.model.gated && (
        <Banner
          kind="warn"
          actions={
            <button type="button" className="btn btn-sm" onClick={() => navigate('settings')}>
              Open Settings
            </button>
          }
        >
          This repository is gated. Accept its terms on huggingface.co, then save a read token in Settings; the
          download is refused without one.
        </Banner>
      )}
      {data.files.length === 0 && (
        <p className="hint">This repository has no GGUF files, so there is nothing here that Saraswati can run.</p>
      )}
      {models.length > 0 && (
        <ul className="plain-list hf-filelist">
          {models.map((row) => (
            <FileRow
              key={row.file.path}
              repo={repo}
              row={row}
              declaredContext={data.model.context_length}
              job={jobs[hfKey(repo, row.file.path)]}
              formOpen={form === row.file.path}
              onForm={(show) => setForm(show ? row.file.path : null)}
            />
          ))}
        </ul>
      )}
      {others.length > 0 && (
        <>
          <div className="eyebrow">Other files, not models on their own</div>
          <ul className="plain-list hf-filelist">
            {others.map((row) => (
              <li key={row.file.path} className="hf-file hf-file-other" data-testid="hf-file-other">
                <div className="hf-file-main">
                  <span className="mono break">{row.file.path}</span>
                  <span className="badge">{row.file.is_projector ? 'vision projector' : 'part of a split model'}</span>
                  {row.downloaded && <span className="badge badge-info">downloaded</span>}
                </div>
                <span className="num muted">{gb(row.file.size_bytes)}</span>
                <span className="hint hf-file-why">
                  {row.file.is_projector
                    ? 'Used next to a model file to read images.'
                    : 'One piece of a model stored in several files.'}
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      <p className="hint">
        Files are kept in <span className="mono break">{data.folder}</span>. Each download is checked against the
        SHA-256 that Hugging Face publishes. Fit is worked out at {tokens(models[0]?.fit.ctx ?? 16384)} tokens of
        context.
      </p>
    </div>
  );
}

function FileRow(props: {
  repo: string;
  row: HfFileRow;
  declaredContext: number | null;
  job: HfJob | undefined;
  formOpen: boolean;
  onForm: (show: boolean) => void;
}) {
  const { repo, row, job } = props;
  const key = hfKey(repo, row.file.path);
  const [last, setLast] = useState<HfRequest | null>(null);

  const start = (request: HfRequest) => {
    setLast(request);
    props.onForm(false);
    clearHfPull(key);
    void startHfPull(request);
  };

  return (
    <li className="hf-file" data-testid="hf-file" data-file={row.file.path}>
      <div className="hf-file-main">
        <span className="mono break">{row.file.path}</span>
        {row.file.quant && <span className="badge">{row.file.quant}</span>}
        <FitBadge fit={row.fit} />
        {row.downloaded && (
          <span className="badge badge-info" data-testid="hf-downloaded">
            downloaded
          </span>
        )}
      </div>
      <span className="num soft hf-file-size">{gb(row.file.size_bytes)}</span>
      <div className="hf-file-action">
        {job?.state !== 'running' && !props.formOpen && (
          <button
            type="button"
            className={`btn btn-sm ${row.fit.fit === 'wont_fit' ? '' : 'btn-primary'}`}
            onClick={() => props.onForm(true)}
            data-testid="hf-download"
          >
            <IconDownload small />
            {row.downloaded ? 'Add as a model' : 'Download'}
          </button>
        )}
      </div>
      <span className="hint hf-file-why" data-testid="hf-fit-explanation">
        {sentence(row.fit.explanation)}
      </span>
      {props.formOpen && (
        <DownloadForm
          repo={repo}
          row={row}
          declaredContext={props.declaredContext}
          onCancel={() => props.onForm(false)}
          onStart={start}
        />
      )}
      {job && (
        <div className="hf-file-wide">
          <HfProgress
            job={job}
            jobKey={key}
            onRetry={() => start(last ?? { repo, file: row.file.path, name: job.name ?? undefined })}
          />
        </div>
      )}
    </li>
  );
}

function DownloadForm(props: {
  repo: string;
  row: HfFileRow;
  declaredContext: number | null;
  onCancel: () => void;
  onStart: (request: HfRequest) => void;
}) {
  const { row } = props;
  const [name, setName] = useState(nameFromFile(row.file.path));
  const [ctx, setCtx] = useState(String(row.fit.ctx || 16384));
  const [provider, setProvider] = useState<'llamacpp' | 'ollama'>('llamacpp');
  const [error, setError] = useState<string | null>(null);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const context = Number(ctx);
    if (!/^[A-Za-z0-9._:-]+$/.test(name.trim())) {
      setError('The name may contain letters, digits, dashes, underscores, dots and colons.');
      return;
    }
    if (!Number.isInteger(context) || context < 1024 || context > 1_048_576) {
      setError('Context must be a whole number of tokens between 1,024 and 1,048,576.');
      return;
    }
    props.onStart({ repo: props.repo, file: row.file.path, name: name.trim(), ctx: context, provider });
  };

  const id = `hf-${row.file.path.replace(/[^A-Za-z0-9]/g, '-')}`;
  return (
    <form className="hf-form hf-file-wide" onSubmit={submit} data-testid="hf-form">
      <div className="hf-form-grid">
        <div className="field">
          <label htmlFor={`${id}-name`}>Name in Saraswati</label>
          <input
            id={`${id}-name`}
            className="input mono"
            value={name}
            spellCheck={false}
            data-autofocus
            autoFocus
            data-testid="hf-name"
            onChange={(event) => setName(event.target.value)}
          />
        </div>
        <div className="field">
          <label htmlFor={`${id}-ctx`}>Context (tokens)</label>
          <input
            id={`${id}-ctx`}
            className="input num"
            inputMode="numeric"
            value={ctx}
            data-testid="hf-ctx"
            onChange={(event) => setCtx(event.target.value)}
          />
          {props.declaredContext && (
            <span className="hint">The model declares up to {tokens(props.declaredContext)}.</span>
          )}
        </div>
        <div className="field">
          <label htmlFor={`${id}-provider`}>Runs with</label>
          <select
            id={`${id}-provider`}
            className="select"
            value={provider}
            data-testid="hf-provider"
            onChange={(event) => setProvider(event.target.value === 'ollama' ? 'ollama' : 'llamacpp')}
          >
            <option value="llamacpp">llama.cpp (runs the file where it is)</option>
            <option value="ollama">Ollama (copies it into Ollama's store)</option>
          </select>
        </div>
      </div>
      {error && <ErrorBanner message={error} />}
      <div className="row-wrap">
        <button type="submit" className="btn btn-primary btn-sm" data-testid="hf-start">
          <IconDownload small />
          {row.downloaded ? 'Add the model' : `Download ${gb(row.file.size_bytes)}`}
        </button>
        <button type="button" className="btn btn-sm" onClick={props.onCancel}>
          Cancel
        </button>
        {row.downloaded && <span className="hint">The file is already on this computer, so nothing is downloaded again.</span>}
      </div>
    </form>
  );
}
