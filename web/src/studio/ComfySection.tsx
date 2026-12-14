// ComfyUI on the Studio screen: whether it is running, and starting, opening and stopping it.
// ComfyUI has no sign-in of its own, so it answers on the computer Saraswati runs on and
// nowhere else; from a phone it can be started and stopped here but not used.

import { useEffect, useState } from 'react';
import { api, describeError } from '../lib/api';
import { Banner, ErrorBanner, Skeleton, toast } from '../ui/primitives';

export interface ComfyStatus {
  installed: boolean;
  root: string | null;
  running: boolean;
  ready: boolean;
  /** Something answers at its address that Saraswati did not start. */
  external: boolean;
  url: string;
  version: string | null;
  pytorch: string | null;
  gpu: string | null;
  busy: boolean | null;
  models_dir: string;
  studio_models_dir: string;
  output_dir: string;
  workflows_dir: string;
  log_path: string;
  hint: string | null;
}

/** True when this page is open on the computer Saraswati runs on. */
function onThisComputer(): boolean {
  return ['127.0.0.1', 'localhost', '[::1]'].includes(window.location.hostname);
}

export function ComfySection() {
  const [status, setStatus] = useState<ComfyStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [doing, setDoing] = useState<'start' | 'stop' | 'open' | null>(null);
  const [failed, setFailed] = useState<string | null>(null);

  const refresh = async () => {
    try {
      setStatus(await api<ComfyStatus>('/comfyui'));
      setError(null);
    } catch (e) {
      setError(describeError(e));
    }
  };

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refresh();
    }, 5000);
    return () => window.clearInterval(timer);
  }, []);

  const act = async (what: 'start' | 'stop' | 'open', body?: unknown) => {
    setDoing(what);
    setFailed(null);
    try {
      const result = await api<ComfyStatus | { stopped?: boolean; opened?: string }>(`/comfyui/${what}`, { body: body ?? {} });
      if (what === 'start') setStatus(result as ComfyStatus);
      if (what === 'open') toast(onThisComputer() ? 'Opened ComfyUI in the browser.' : 'Opened ComfyUI in the browser on the PC.');
    } catch (e) {
      setFailed(describeError(e));
    } finally {
      setDoing(null);
      void refresh();
    }
  };

  const local = onThisComputer();
  const up = Boolean(status?.running && status.ready);

  return (
    <section className="section" aria-labelledby="comfy-title" data-testid="comfy-section">
      <div className="section-head">
        <h2 className="section-title" id="comfy-title">
          ComfyUI
        </h2>
        <span className="section-note">For what the form above does not do</span>
      </div>
      {error && !status && <ErrorBanner message={`ComfyUI's status could not be read. ${error}`} onRetry={() => void refresh()} />}
      {!status && !error && (
        <div className="card card-pad stack">
          <Skeleton width="40%" />
          <Skeleton width="80%" />
        </div>
      )}
      {status && (
        <article className="card rec" data-testid="comfy-card" data-running={String(up)} data-installed={String(status.installed)}>
          <div className="rec-main">
            <div className="row-wrap">
              <h3>ComfyUI{status.version ? ` ${status.version}` : ''}</h3>
              {!status.installed ? (
                <span className="badge">not installed</span>
              ) : up ? (
                <span className="badge badge-ok" data-testid="comfy-running">
                  {status.busy ? 'working' : 'running'}
                </span>
              ) : status.running ? (
                <span className="badge badge-info">starting</span>
              ) : (
                <span className="badge">not running</span>
              )}
              <span className="badge">this computer only</span>
            </div>
            <p className="rec-notes">
              A workshop where pictures, clips and sound are made by wiring steps together. Use it for its own
              workflows and for models the Studio does not list. It shares the Studio's text encoders and VAEs; the
              Studio's main model files are in a format of their own, so ComfyUI has its own copy of Z-Image Turbo. A
              starter workflow ("Z-Image Turbo (Saraswati)") is in its list of workflows.
            </p>
            {!status.installed && <Banner kind="warn">{status.hint ?? 'ComfyUI is not installed.'}</Banner>}
            {status.external && (
              <Banner kind="info">
                A ComfyUI that Saraswati did not start is answering at {status.url}. Saraswati leaves it alone, and
                cannot take the GPU back from it.
              </Banner>
            )}
            {!local && status.installed && (
              <p className="muted" data-testid="comfy-remote-note">
                ComfyUI has no sign-in, so it only answers on the PC itself, not on this device. You can start and stop
                it from here; use it at the PC.
              </p>
            )}
            <p className="muted">
              Starting it unloads the chat model so that it has the GPU. When you chat or use the Studio again,
              ComfyUI is asked to let go of its models and stays open; if it is in the middle of something, chat waits
              and says so. It is started offline: its page cannot reach the internet and its cloud nodes are off.
            </p>
            {up && status.gpu && (
              <div className="row-wrap muted rec-meta">
                <span>PyTorch {status.pytorch}</span>
                <span className="break">{status.gpu}</span>
              </div>
            )}
            <div className="row-wrap muted rec-meta">
              <span className="break">
                What you make: <span className="mono">{status.output_dir}</span>
              </span>
              <span className="break">
                Its own models: <span className="mono">{status.models_dir}</span>
              </span>
            </div>
            {failed && <ErrorBanner message={failed} />}
          </div>
          <div className="rec-side">
            <div className="stack">
              {up ? (
                <>
                  <button type="button" className="btn btn-primary" disabled={doing !== null} onClick={() => void act('open')} data-testid="comfy-open">
                    {doing === 'open' && <span className="spinner" />}
                    {local ? 'Open ComfyUI' : 'Open it on the PC'}
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm btn-quiet"
                    disabled={doing !== null}
                    onClick={() => void act('stop', { force: Boolean(status.busy) && window.confirm('ComfyUI is working on something. Stop it anyway?') })}
                    data-testid="comfy-stop"
                  >
                    {doing === 'stop' && <span className="spinner" />}
                    Stop
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={!status.installed || status.external || doing !== null || status.running}
                  onClick={() => void act('start')}
                  data-testid="comfy-start"
                >
                  {(doing === 'start' || status.running) && <span className="spinner" />}
                  Start ComfyUI
                </button>
              )}
              {doing === 'start' && <span className="hint">Starting takes up to a minute the first time.</span>}
            </div>
          </div>
        </article>
      )}
    </section>
  );
}
