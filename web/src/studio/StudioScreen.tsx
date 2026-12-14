// The Studio: pictures and short clips made on this computer. One thing is made at a time, the
// GPU is handed over from chat while it happens, and everything made is kept in a gallery.

import { useEffect, useMemo, useRef, useState, type FormEvent } from 'react';
import { describeError } from '../lib/api';
import { ago, gb, gbNumber, speed } from '../lib/format';
import { useStore } from '../lib/store';
import { IconAlert, IconDownload, IconImage, IconRefresh, IconStop, IconTrash, IconX } from '../ui/icons';
import { Banner, ConfirmDialog, ErrorBanner, Skeleton, toast } from '../ui/primitives';
import { ComfySection } from './ComfySection';
import {
  STATUS_TEXT,
  cancelGeneration,
  cancelStudioPull,
  clearStudioPull,
  deleteGeneration,
  fetchGeneration,
  isActive,
  readPicture,
  refreshGenerations,
  refreshStudio,
  released,
  removeStudioModel,
  seconds,
  stageText,
  startGeneration,
  startStudioPull,
  stepShare,
  studioStore,
  took,
  useMedia,
  type Generation,
  type PullState,
  type StudioKind,
  type StudioModel,
  type StudioStatus,
} from './studio';

const KIND_WORD: Record<StudioKind, string> = { image: 'picture', video: 'clip' };

export function StudioScreen({ id }: { id: string | null }) {
  const status = useStore(studioStore, (s) => s.status);
  const error = useStore(studioStore, (s) => s.error);
  const generations = useStore(studioStore, (s) => s.generations);
  const generationsError = useStore(studioStore, (s) => s.generationsError);
  const [selected, setSelected] = useState<string | null>(id);
  const [reuse, setReuse] = useState<Generation | null>(null);

  const active = status?.active && isActive(status.active) ? status.active : null;
  const activeId = active?.id ?? null;

  useEffect(() => {
    void refreshStudio();
    void refreshGenerations();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshStudio();
    }, 4000);
    return () => window.clearInterval(timer);
  }, []);

  // While something is being made, ask how it is going often; when it ends, show it.
  useEffect(() => {
    if (!activeId) return;
    let alive = true;
    const tick = async () => {
      try {
        const current = await fetchGeneration(activeId);
        if (!alive) return;
        if (!isActive(current)) {
          setSelected(current.id);
          void refreshStudio();
          void refreshGenerations();
        }
      } catch {
        // The next tick tries again; the status poll reports a server that has gone away.
      }
    };
    const timer = window.setInterval(() => void tick(), 800);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [activeId]);

  // The slower status check can be the first to notice that a generation has ended. The loop
  // above stops with it, so its last word may still be "working": ask once more how it ended.
  const lastActive = useRef<string | null>(null);
  useEffect(() => {
    const before = lastActive.current;
    lastActive.current = activeId;
    if (!before || before === activeId) return;
    setSelected(before);
    void fetchGeneration(before).catch(() => undefined);
    void refreshGenerations();
  }, [activeId]);

  const shown = useMemo(() => {
    if (active) return active;
    const list = generations ?? [];
    return list.find((g) => g.id === selected) ?? list[0] ?? null;
  }, [active, generations, selected]);

  return (
    <div className="screen" data-testid="studio-screen">
      <div className="screen-inner studio">
        <header className="screen-head">
          <div>
            <h1 className="screen-title">Studio</h1>
            <p className="screen-lead">
              Pictures and short clips made on this computer from a description. One is made at a time; chat models
              are unloaded while it happens and come back when you next send a message.
            </p>
          </div>
        </header>

        {error && !status && <ErrorBanner message={`The Studio's status could not be read. ${error}`} onRetry={() => void refreshStudio()} />}
        {status && !status.runtime.installed && (
          <Banner kind="warn" testId="studio-no-runtime">
            {status.runtime.hint ?? 'The image and video runtime is not installed.'}
          </Banner>
        )}
        {status?.lab_job && (
          <Banner kind="info">A Lab job is using the GPU. The Studio can make something once it has finished.</Banner>
        )}

        <div className="studio-top">
          <MakeForm status={status} busy={Boolean(active)} reuse={reuse} onStarted={(g) => setSelected(g.id)} />
          <Stage generation={shown} models={status?.models ?? []} onReuse={setReuse} onGone={() => setSelected(null)} />
        </div>

        <Gallery
          generations={generations}
          error={generationsError}
          shownId={shown?.id ?? null}
          onOpen={(g) => {
            setSelected(g.id);
            document.querySelector('[data-testid="studio-stage"]')?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
          }}
        />

        <ModelsSection status={status} />

        <ComfySection />
      </div>
    </div>
  );
}

// --- the form -------------------------------------------------------------------------------------

function MakeForm(props: {
  status: StudioStatus | null;
  busy: boolean;
  reuse: Generation | null;
  onStarted: (generation: Generation) => void;
}) {
  const { status, busy, reuse } = props;
  const pulls = useStore(studioStore, (s) => s.pulls);
  const [kind, setKind] = useState<StudioKind>('image');
  const [modelId, setModelId] = useState<string | null>(null);
  const [prompt, setPrompt] = useState('');
  const [negative, setNegative] = useState('');
  const [sizeIndex, setSizeIndex] = useState(0);
  const [clipSeconds, setClipSeconds] = useState<number | null>(null);
  const [steps, setSteps] = useState('');
  const [seed, setSeed] = useState('');
  const [picture, setPicture] = useState<{ name: string; data: string } | null>(null);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);

  const models = useMemo(() => (status?.models ?? []).filter((m) => m.kind === kind), [status, kind]);
  const model = models.find((m) => m.id === modelId) ?? models.find((m) => m.installed) ?? models[0] ?? null;

  // "Use these settings again" on a finished result fills the form.
  useEffect(() => {
    if (!reuse) return;
    setKind(reuse.kind);
    setModelId(reuse.model);
    setPrompt(reuse.prompt);
    setNegative(reuse.params.negative_prompt ?? '');
    setSeed(reuse.params.seed != null ? String(reuse.params.seed) : '');
    setSteps('');
    setClipSeconds(reuse.params.seconds ?? null);
    const all = status?.models.find((m) => m.id === reuse.model);
    const index = all ? all.sizes.findIndex((s) => s.width === reuse.params.width && s.height === reuse.params.height) : -1;
    setSizeIndex(index >= 0 ? index : 0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [reuse]);

  const size = model ? (model.sizes[sizeIndex] ?? model.sizes[0]) : undefined;
  const takesPicture = Boolean(model && (model.edits || model.start_image));
  const length = clipSeconds ?? model?.default_seconds ?? 3;
  const pull = model ? pulls[model.id] : undefined;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!model || !size) return;
    setSending(true);
    setError(null);
    try {
      const stepCount = steps.trim() && !model.fixed_steps ? Number(steps) : undefined;
      const seedValue = seed.trim() ? Number(seed) : undefined;
      if (stepCount !== undefined && (!Number.isInteger(stepCount) || stepCount < 1 || stepCount > 60)) {
        throw new Error('Steps must be a whole number from 1 to 60.');
      }
      if (seedValue !== undefined && (!Number.isInteger(seedValue) || seedValue < 0 || seedValue > 4294967295)) {
        throw new Error('The seed must be a whole number from 0 to 4,294,967,295.');
      }
      const generation = await startGeneration({
        model: model.id,
        prompt,
        negative_prompt: negative.trim() || undefined,
        width: size.width,
        height: size.height,
        steps: stepCount,
        seed: seedValue,
        seconds: model.kind === 'video' ? length : undefined,
        image: takesPicture && picture ? picture.data : undefined,
      });
      props.onStarted(generation);
    } catch (e) {
      setError(describeError(e));
    } finally {
      setSending(false);
    }
  };

  const choosePicture = async (file: File | undefined) => {
    if (!file) return;
    if (file.size > 20 * 1024 * 1024) {
      setError('That picture is larger than 20 MB. Choose a smaller one.');
      return;
    }
    try {
      setPicture({ name: file.name, data: await readPicture(file) });
      setError(null);
    } catch (e) {
      setError(describeError(e));
    }
  };

  const blocked = !status
    ? 'Loading'
    : !status.runtime.installed
      ? 'The image and video runtime is not installed.'
      : status.lab_job
        ? 'A Lab job is using the GPU.'
        : busy
          ? 'Something is being made already. Wait for it, or stop it.'
          : null;

  return (
    <form className="card card-pad stack studio-form" onSubmit={(e) => void submit(e)} data-testid="studio-form">
      <div className="segmented studio-kind" role="tablist" aria-label="What to make">
        {(['image', 'video'] as StudioKind[]).map((k) => (
          <button
            key={k}
            type="button"
            role="tab"
            aria-selected={kind === k}
            aria-checked={kind === k}
            onClick={() => {
              setKind(k);
              setModelId(null);
              setSizeIndex(0);
              setPicture(null);
            }}
            data-testid={`studio-kind-${k}`}
          >
            {k === 'image' ? 'Picture' : 'Clip'}
          </button>
        ))}
      </div>

      {!status ? (
        <div className="stack">
          <Skeleton width="60%" />
          <Skeleton width="90%" height="5rem" />
        </div>
      ) : (
        <>
          <fieldset className="studio-models" aria-label="Model">
            {models.map((m) => (
              <label key={m.id} className="studio-model" data-selected={String(m.id === model?.id)} data-testid={`studio-model-${m.id}`}>
                <input
                  type="radio"
                  name="studio-model"
                  className="sr-only"
                  checked={m.id === model?.id}
                  onChange={() => {
                    setModelId(m.id);
                    setSizeIndex(0);
                  }}
                />
                <span className="row-wrap">
                  <strong>{m.title}</strong>
                  {m.installed ? <span className="badge badge-ok">ready</span> : <span className="badge">not downloaded</span>}
                  {m.caveat && (
                    <span className="badge badge-warn" data-testid="studio-slow-badge">
                      large for this PC
                    </span>
                  )}
                </span>
                <span className="soft">{m.about}</span>
                {m.speed && <span className="hint">{m.speed}</span>}
                {m.caveat && (
                  <span className="studio-caveat" data-testid="studio-caveat">
                    <IconAlert small /> {m.caveat}
                  </span>
                )}
              </label>
            ))}
          </fieldset>

          {model && !model.installed && <DownloadRow model={model} pull={pull} disk={status.disk_free_gb} />}

          <div className="field">
            <label htmlFor="studio-prompt">Describe what you want to see</label>
            <textarea
              id="studio-prompt"
              className="textarea"
              rows={4}
              maxLength={4000}
              value={prompt}
              placeholder={
                kind === 'image'
                  ? 'A white lotus floating on a still pond at dawn, soft golden light, mist over the water'
                  : 'A slow push in on a white lotus opening on a still pond at dawn, mist drifting across the water'
              }
              onChange={(e) => setPrompt(e.target.value)}
              data-testid="studio-prompt"
            />
          </div>

          {model && (
            <div className="studio-options">
              <div className="field">
                <span className="label" id="studio-size-label">
                  Shape
                </span>
                <div className="segmented" role="radiogroup" aria-labelledby="studio-size-label">
                  {model.sizes.map((s, index) => (
                    <button
                      key={`${s.width}x${s.height}`}
                      type="button"
                      role="radio"
                      aria-checked={index === sizeIndex}
                      aria-selected={index === sizeIndex}
                      title={`${s.width} x ${s.height}`}
                      onClick={() => setSizeIndex(index)}
                    >
                      {s.label}
                    </button>
                  ))}
                </div>
                {size && (
                  <span className="hint num">
                    {size.width} x {size.height} pixels
                  </span>
                )}
                {size?.note && (
                  <span className="studio-caveat" data-testid="studio-size-note">
                    <IconAlert small /> {size.note}
                  </span>
                )}
              </div>
              {model.kind === 'video' && model.max_seconds && (
                <div className="field">
                  <label htmlFor="studio-seconds">Length</label>
                  <select id="studio-seconds" className="select" value={length} onChange={(e) => setClipSeconds(Number(e.target.value))} data-testid="studio-seconds">
                    {Array.from({ length: model.max_seconds }, (_, i) => i + 1).map((n) => (
                      <option key={n} value={n}>
                        {n} {n === 1 ? 'second' : 'seconds'}
                      </option>
                    ))}
                  </select>
                  <span className="hint">{model.fps} frames a second, no sound.</span>
                </div>
              )}
            </div>
          )}

          {takesPicture && model && (
            <div className="field">
              <span className="label">{model.kind === 'video' ? 'Start from a picture (optional)' : 'Change a picture (optional)'}</span>
              <div className="row-wrap">
                <input ref={fileInput} type="file" accept="image/png,image/jpeg,image/webp" className="sr-only" tabIndex={-1} onChange={(e) => void choosePicture(e.target.files?.[0])} data-testid="studio-picture-input" />
                {picture ? (
                  <span className="studio-picture">
                    <img src={picture.data} alt="" />
                    <span className="truncate">{picture.name}</span>
                    <button
                      type="button"
                      className="btn btn-icon btn-quiet"
                      aria-label="Remove the picture"
                      onClick={() => {
                        setPicture(null);
                        if (fileInput.current) fileInput.current.value = '';
                      }}
                    >
                      <IconX small />
                    </button>
                  </span>
                ) : (
                  <button type="button" className="btn btn-sm" onClick={() => fileInput.current?.click()}>
                    <IconImage small />
                    Choose a picture
                  </button>
                )}
              </div>
              <span className="hint">
                {model.kind === 'video'
                  ? 'The clip begins on this picture and moves on from it as you describe.'
                  : 'Say what should change. Without a picture, a new one is made from the description alone.'}
              </span>
            </div>
          )}

          <details className="studio-more">
            <summary>More settings</summary>
            <div className="studio-options">
              <div className="field">
                <label htmlFor="studio-steps">Steps</label>
                <input
                  id="studio-steps"
                  className="input num"
                  inputMode="numeric"
                  placeholder={String(model?.steps ?? '')}
                  value={model?.fixed_steps ? '' : steps}
                  disabled={model?.fixed_steps}
                  onChange={(e) => setSteps(e.target.value)}
                />
                <span className="hint">
                  {model?.fixed_steps ? `This model always takes ${model.steps}.` : 'More steps take longer and rarely look better past the default.'}
                </span>
              </div>
              <div className="field">
                <label htmlFor="studio-seed">Seed</label>
                <input id="studio-seed" className="input num" inputMode="numeric" placeholder="random" value={seed} onChange={(e) => setSeed(e.target.value)} data-testid="studio-seed" />
                <span className="hint">The same seed and settings give the same result.</span>
              </div>
              <div className="field studio-wide">
                <label htmlFor="studio-negative">Leave out</label>
                <input id="studio-negative" className="input" value={negative} placeholder="blurry, watermark" onChange={(e) => setNegative(e.target.value)} />
                <span className="hint">Things you do not want to see. The fast models here mostly ignore this.</span>
              </div>
            </div>
          </details>

          {error && <ErrorBanner message={error} />}

          <div className="row-wrap">
            <button
              type="submit"
              className="btn btn-primary"
              disabled={Boolean(blocked) || sending || !model?.installed || !prompt.trim()}
              title={blocked ?? (!model?.installed ? 'Download the model first' : undefined)}
              data-testid="studio-make"
            >
              {sending && <span className="spinner" />}
              {kind === 'image' ? 'Make the picture' : 'Make the clip'}
            </button>
            {blocked && blocked !== 'Loading' && <span className="hint">{blocked}</span>}
          </div>
        </>
      )}
    </form>
  );
}

function DownloadRow({ model, pull, disk }: { model: StudioModel; pull: PullState | undefined; disk: number | null }) {
  const share = pull?.state === 'running' && pull.total ? Math.min(100, ((pull.completed ?? 0) / pull.total) * 100) : null;
  return (
    <div className="studio-download" data-testid="studio-download">
      {pull?.state === 'running' ? (
        <div className="stack">
          <div className="row">
            <span className="grow truncate">
              {pull.file ? `File ${pull.index} of ${pull.of}: ${pull.file}` : 'Starting'}
              {pull.status && pull.status !== 'downloading' ? ` (${pull.status})` : ''}
            </span>
            <span className="num muted">{share != null ? `${share.toFixed(0)}%` : ''}</span>
          </div>
          <div className={`progress${share == null ? ' progress-indeterminate' : ''}`}>
            <span style={share != null ? { width: `${share}%` } : undefined} />
          </div>
          <div className="row">
            <span className="hint grow num">
              {pull.total ? `${gb(pull.completed ?? 0)} of ${gb(pull.total)}` : ''}
              {pull.bytes_per_sec ? `, ${speed(pull.bytes_per_sec)}` : ''}
            </span>
            <button type="button" className="btn btn-sm" onClick={() => cancelStudioPull(model.id)}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <div className="stack">
          {pull?.state === 'error' && <ErrorBanner message={`The download failed. ${pull.error ?? ''}`} />}
          {pull?.state === 'cancelled' && <p className="hint">Cancelled. What was downloaded is kept, so downloading again carries on.</p>}
          <div className="row-wrap">
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => {
                clearStudioPull(model.id);
                void startStudioPull(model.id);
              }}
              data-testid="studio-download-start"
            >
              <IconDownload small />
              Download {model.title}
            </button>
            <span className="hint num">
              {model.missing_gb.toFixed(1)} GB from Hugging Face{disk != null ? `; ${gbNumber(disk, 0)} free on the disk` : ''}.
            </span>
          </div>
          {model.licence_note && (
            <p className="hint">
              <strong>{model.licence}.</strong> {model.licence_note}
            </p>
          )}
        </div>
      )}
    </div>
  );
}

// --- the stage: what is being made, or the chosen result --------------------------------------------

function Stage(props: {
  generation: Generation | null;
  models: StudioModel[];
  onReuse: (generation: Generation) => void;
  onGone: () => void;
}) {
  const { generation } = props;
  const [deleting, setDeleting] = useState(false);
  const { url, failed } = useMedia(generation);
  const model = props.models.find((m) => m.id === generation?.model);
  const [now, setNow] = useState(Date.now());
  const working = isActive(generation);

  useEffect(() => {
    if (!working) return;
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, [working]);

  if (!generation) {
    return (
      <section className="card studio-stage studio-stage-empty" data-testid="studio-stage">
        <IconImage />
        <strong>Nothing has been made yet</strong>
        <span className="soft">Describe a picture or a clip on the left. What you make appears here and stays in the gallery below.</span>
      </section>
    );
  }

  const word = KIND_WORD[generation.kind];
  const steps = stepShare(generation.progress);
  const elapsed = generation.started_at ? (now - generation.started_at) / 1000 : 0;
  const ratio = generation.params.width && generation.params.height ? `${generation.params.width} / ${generation.params.height}` : '1 / 1';

  return (
    <section className="card studio-stage" data-testid="studio-stage" data-status={generation.status} data-generation={generation.id}>
      <div className="studio-canvas" style={{ aspectRatio: ratio }}>
        {working ? (
          <div className="studio-working" role="status" data-testid="studio-progress">
            <span className="spinner studio-spinner" />
            <strong>{generation.status === 'cancelling' ? 'Stopping' : stageText(generation.progress, generation.kind)}</strong>
            {steps && (
              <span className="num soft">
                Step {steps.done} of {steps.total}
              </span>
            )}
            <div className={`progress${steps ? '' : ' progress-indeterminate'}`}>
              <span style={steps ? { width: `${(steps.done / steps.total) * 100}%` } : undefined} />
            </div>
            <span className="hint num">{generation.started_at ? `${seconds(elapsed)} so far` : 'Starting'}</span>
          </div>
        ) : generation.status === 'succeeded' ? (
          failed ? (
            <div className="studio-working">
              <IconAlert />
              <span className="soft">The file is no longer on this computer.</span>
            </div>
          ) : !url ? (
            <div className="studio-working">
              <span className="spinner" />
            </div>
          ) : generation.kind === 'video' ? (
            <video src={url} controls loop autoPlay muted playsInline data-testid="studio-result-video" />
          ) : (
            <img src={url} alt={generation.prompt} data-testid="studio-result-image" />
          )
        ) : (
          <div className="studio-working" data-testid="studio-failed">
            <IconAlert />
            <strong>{generation.status === 'failed' ? `The ${word} could not be made` : `The ${word} was ${STATUS_TEXT[generation.status]}`}</strong>
            {generation.error && <span className="soft break">{generation.error}</span>}
          </div>
        )}
      </div>

      <div className="studio-caption">
        <p className="studio-prompt break">{generation.prompt}</p>
        <div className="row-wrap muted studio-meta">
          <span>{model?.title ?? generation.model}</span>
          {generation.params.width && (
            <span className="num">
              {generation.params.width} x {generation.params.height}
            </span>
          )}
          {generation.kind === 'video' && generation.params.seconds && <span className="num">{generation.params.seconds} s</span>}
          {generation.params.seed != null && <span className="num">seed {generation.params.seed}</span>}
          {took(generation) && generation.status === 'succeeded' && <span className="num">took {took(generation)}</span>}
          {!working && <span>{ago(generation.created_at)}</span>}
        </div>
        <div className="row-wrap">
          {working ? (
            <button
              type="button"
              className="btn"
              disabled={generation.status === 'cancelling'}
              onClick={() => void cancelGeneration(generation.id).catch((e: unknown) => toast(describeError(e), 'bad'))}
              data-testid="studio-stop"
            >
              <IconStop small />
              Stop
            </button>
          ) : (
            <>
              {url && (
                <a className="btn btn-sm" href={url} download={`saraswati-${generation.id.slice(0, 8)}.${generation.file?.split('.').pop() ?? 'png'}`}>
                  <IconDownload small />
                  Save a copy
                </a>
              )}
              <button type="button" className="btn btn-sm" onClick={() => props.onReuse({ ...generation })} data-testid="studio-reuse">
                <IconRefresh small />
                Use these settings again
              </button>
              <button type="button" className="btn btn-sm btn-quiet" onClick={() => setDeleting(true)} data-testid="studio-delete">
                <IconTrash small />
                Delete
              </button>
            </>
          )}
        </div>
      </div>

      {deleting && (
        <ConfirmDialog
          title={`Delete this ${word}?`}
          confirm="Delete"
          danger
          onClose={() => setDeleting(false)}
          onConfirm={async () => {
            await deleteGeneration(generation.id);
            props.onGone();
          }}
        >
          <p>Its file is removed from this computer. This cannot be undone.</p>
        </ConfirmDialog>
      )}
    </section>
  );
}

// --- the gallery ----------------------------------------------------------------------------------

function Gallery(props: {
  generations: Generation[] | null;
  error: string | null;
  shownId: string | null;
  onOpen: (generation: Generation) => void;
}) {
  const made = (props.generations ?? []).filter((g) => g.status === 'succeeded' && g.file);
  return (
    <section className="section" aria-labelledby="studio-gallery-title" data-testid="studio-gallery">
      <div className="section-head">
        <h2 className="section-title" id="studio-gallery-title">
          Made here
        </h2>
        {props.generations && <span className="section-note">{made.length === 0 ? 'Nothing yet' : `${made.length} kept on this computer`}</span>}
      </div>
      {props.error && !props.generations && <ErrorBanner message={`The gallery could not be loaded. ${props.error}`} onRetry={() => void refreshGenerations()} />}
      {props.generations && made.length === 0 && (
        <div className="card card-pad empty-card">
          <strong>The gallery is empty</strong>
          <span>Every picture and clip you make is kept here until you delete it.</span>
        </div>
      )}
      <div className="studio-grid">
        {made.map((g) => (
          <Thumb key={g.id} generation={g} current={g.id === props.shownId} onOpen={() => props.onOpen(g)} />
        ))}
      </div>
    </section>
  );
}

function Thumb({ generation, current, onOpen }: { generation: Generation; current: boolean; onOpen: () => void }) {
  const holder = useRef<HTMLButtonElement>(null);
  const [seen, setSeen] = useState(false);
  // Files are fetched only once their tile scrolls into view.
  useEffect(() => {
    const node = holder.current;
    if (!node || seen) return;
    if (!('IntersectionObserver' in window)) {
      setSeen(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) setSeen(true);
      },
      { rootMargin: '200px' },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [seen]);
  const { url } = useMedia(generation, seen);
  return (
    <button
      ref={holder}
      type="button"
      className="studio-thumb"
      aria-current={current ? 'true' : undefined}
      aria-label={`${generation.kind === 'video' ? 'Clip' : 'Picture'}: ${generation.prompt}`}
      title={generation.prompt}
      onClick={onOpen}
      data-testid="studio-thumb"
      data-kind={generation.kind}
    >
      {url ? generation.kind === 'video' ? <video src={url} muted loop playsInline preload="metadata" /> : <img src={url} alt="" loading="lazy" /> : <span className="skeleton" />}
      {generation.kind === 'video' && <span className="studio-thumb-tag">clip</span>}
    </button>
  );
}

// --- the models -----------------------------------------------------------------------------------

function ModelsSection({ status }: { status: StudioStatus | null }) {
  const pulls = useStore(studioStore, (s) => s.pulls);
  const [removing, setRemoving] = useState<StudioModel | null>(null);
  return (
    <section className="section" aria-labelledby="studio-models-title" data-testid="studio-models">
      <div className="section-head">
        <h2 className="section-title" id="studio-models-title">
          Picture and clip models
        </h2>
        {status && (
          <span className="section-note break">
            Kept in <span className="mono">{status.models_dir}</span>
          </span>
        )}
      </div>
      {!status ? (
        <div className="card card-pad stack">
          <Skeleton width="40%" />
          <Skeleton width="80%" />
        </div>
      ) : (
        <div className="rec-list">
          {status.models.map((model) => {
            const pull = pulls[model.id];
            return (
              <article key={model.id} className="card rec" data-testid="studio-model-row" data-model={model.id} data-installed={String(model.installed)}>
                <div className="rec-main">
                  <div className="row-wrap">
                    <h3>{model.title}</h3>
                    <span className="badge">{model.kind === 'video' ? 'clips' : 'pictures'}</span>
                    {model.installed ? <span className="badge badge-ok">downloaded</span> : <span className="badge">not downloaded</span>}
                    {model.caveat && <span className="badge badge-warn">large for this PC</span>}
                  </div>
                  <p className="rec-notes">{model.about}</p>
                  {model.speed && <p className="muted">{model.speed}</p>}
                  {model.caveat && (
                    <p className="studio-caveat">
                      <IconAlert small /> {model.caveat}
                    </p>
                  )}
                  {model.licence_note && (
                    <p className="muted" data-testid="studio-licence-note">
                      <strong>{model.licence}.</strong> {model.licence_note}
                    </p>
                  )}
                  <div className="row-wrap muted rec-meta">
                    <span className="num">{model.download_gb.toFixed(1)} GB on disk</span>
                    <span>{model.licence}</span>
                    <span>{model.publisher}</span>
                    <span>released {released(model.released)}</span>
                    {model.edits && <span>changes pictures too</span>}
                    {model.start_image && <span>can start from a picture</span>}
                  </div>
                </div>
                <div className="rec-side">
                  {model.installed ? (
                    <div className="stack">
                      <span className="hint">On this computer.</span>
                      <button type="button" className="btn btn-sm btn-quiet" onClick={() => setRemoving(model)} data-testid="studio-model-remove">
                        <IconTrash small />
                        Remove
                      </button>
                    </div>
                  ) : (
                    <DownloadRow model={{ ...model, licence_note: null }} pull={pull} disk={status.disk_free_gb} />
                  )}
                </div>
              </article>
            );
          })}
        </div>
      )}
      {removing && (
        <ConfirmDialog
          title={`Remove ${removing.title}?`}
          confirm="Remove"
          danger
          onClose={() => setRemoving(null)}
          onConfirm={async () => {
            await removeStudioModel(removing.id);
          }}
        >
          <p>
            Its files are deleted from this computer (up to {removing.download_gb.toFixed(1)} GB; files another downloaded model
            also uses are kept). What you made with it stays in the gallery. It can be downloaded again at any time.
          </p>
        </ConfirmDialog>
      )}
    </section>
  );
}
