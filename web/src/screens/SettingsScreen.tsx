import { useEffect, useState, type ReactNode } from 'react';
import { forgetPresets } from '../chat/Pickers';
import { api, describeError, setToken } from '../lib/api';
import { appStore, effectiveScale, refreshStatus, setUi } from '../lib/app';
import { useStore } from '../lib/store';
import type { HfTokenStatus, Preset, ProviderConfig, RemoteLink, SettingsResponse } from '../lib/types';
import { IconMoon, IconPlus, IconSun, IconTrash } from '../ui/icons';
import { Banner, ConfirmDialog, CopyButton, ErrorBanner, Skeleton, SkeletonRows, Switch, toast, useLoad } from '../ui/primitives';

const PATH_LABELS: Record<string, string> = {
  data_dir: 'Data folder',
  database: 'Database (conversations, settings, audit log)',
  mcp_config: 'MCP configuration',
  models_dir: 'Ollama model files',
  workspace: 'Workspace (where tools write)',
  tools_dir: 'Bundled runtimes',
  logs: 'Logs',
};

const SCALE_STOPS = [75, 100, 125, 150, 200, 250, 300];

export function SettingsScreen() {
  const settings = useLoad<SettingsResponse>(() => api<SettingsResponse>('/settings'));
  const [restart, setRestart] = useState(false);
  const data = settings.data;

  const save = async (body: Record<string, unknown>, done?: string): Promise<boolean> => {
    try {
      const next = await api<SettingsResponse>('/settings', { method: 'PUT', body });
      settings.set(next);
      if (next.restart_needed) setRestart(true);
      if (done) toast(done);
      return true;
    } catch (error) {
      toast(`The setting was not saved. ${describeError(error)}`, 'bad');
      return false;
    }
  };

  return (
    <div className="screen" data-testid="settings-screen">
      <div className="screen-inner settings">
        <header className="screen-head">
          <div>
            <h1 className="screen-title">Settings</h1>
            <p className="screen-lead">How Saraswati looks, where it keeps things, and how it reaches the model runtimes.</p>
          </div>
        </header>

        {restart && (
          <Banner kind="warn" testId="restart-needed">
            <strong>Restart needed.</strong> This change takes effect the next time the Saraswati server starts. Stop it
            and run <code>saraswati serve</code> again, or restart the app.
          </Banner>
        )}
        {settings.error && <ErrorBanner message={`Settings could not be loaded. ${settings.error}`} onRetry={() => void settings.reload()} />}

        <Appearance />

        <Group title="Use from your phone" note="Same Wi-Fi only">
          {!data ? (
            <SkeletonRows rows={3} />
          ) : (
            <PhoneAccess server={data.server} onToggle={(next) => save({ lan_access: next })} />
          )}
        </Group>

        <Group title="Remote access over Tailscale" note="Off unless you switch it on">
          {!data ? (
            <SkeletonRows rows={2} />
          ) : (
            <>
              <div className="setting-row">
                <div className="grow">
                  <strong>Reach Saraswati from your other devices over Tailscale</strong>
                  <p className="hint">
                    When on, the server also listens on this computer's Tailscale address, and only there: never on
                    the local network or the internet. Every request still needs the access token. It is{' '}
                    {data.server.remote_access ? 'on' : 'off'} now.
                  </p>
                  <p className="hint">
                    {data.server.tailscale_address ? (
                      <>
                        Tailscale address:{' '}
                        <span className="mono">
                          {data.server.tailscale_address}:{data.server.port}
                        </span>
                      </>
                    ) : (
                      'No Tailscale interface was found on this computer, so switching this on has no effect until Tailscale is running.'
                    )}
                  </p>
                </div>
                <Switch
                  checked={data.server.remote_access}
                  onChange={(next) => void save({ remote_access: next })}
                  label="Remote access over Tailscale"
                  testId="remote-access"
                />
              </div>
            </>
          )}
        </Group>

        <Group title="Model runtimes" note="Where models are run">
          {!data ? <SkeletonRows rows={3} /> : <Providers providers={data.providers} onSave={(providers) => save({ providers }, 'Providers saved.')} />}
        </Group>

        <Group title="Chat and tools">
          {!data ? (
            <SkeletonRows rows={2} />
          ) : (
            <StepLimit value={data.max_steps} onSave={(steps) => save({ max_steps: steps }, 'Step limit saved.')} />
          )}
        </Group>

        <Group title="Ollama" note="Applies to every model it runs">
          {!data ? (
            <SkeletonRows rows={2} />
          ) : (
            <OllamaRuntimeForm
              runtime={data.runtime.ollama}
              onSave={(ollama) => save({ ollama }, 'Ollama settings saved.')}
            />
          )}
        </Group>

        <Group title="Hugging Face" note="Download only">
          <HuggingFaceToken />
        </Group>

        <Group title="System prompt presets" note="Offered in each conversation">
          {!data ? (
            <SkeletonRows rows={3} />
          ) : (
            <Presets
              presets={data.presets}
              onSave={async (presets) => {
                const ok = await save({ presets }, 'Presets saved.');
                if (ok) forgetPresets();
                return ok;
              }}
            />
          )}
        </Group>

        <Group title="Storage" note="Read-only">
          {!data ? (
            <SkeletonRows rows={5} />
          ) : (
            <ul className="plain-list pathrows" data-testid="storage-paths">
              {Object.entries(data.paths).map(([key, value]) => (
                <li key={key}>
                  <div className="grow">
                    <div className="label">{PATH_LABELS[key] ?? key}</div>
                    <div className="mono break">{value ?? 'not set'}</div>
                  </div>
                  {value && <CopyButton text={value} label="Copy path" />}
                </li>
              ))}
            </ul>
          )}
        </Group>

        <Group title="This browser">
          <Forget version={data?.version ?? null} />
        </Group>
      </div>
    </div>
  );
}

function Group({ title, note, children }: { title: string; note?: string; children: ReactNode }) {
  const id = `set-${title.toLowerCase().replace(/[^a-z]+/g, '-')}`;
  return (
    <section className="section" aria-labelledby={id}>
      <div className="section-head">
        <h2 className="section-title" id={id}>
          {title}
        </h2>
        {note && <span className="section-note">{note}</span>}
      </div>
      <div className="card card-pad stack">{children}</div>
    </section>
  );
}

// --- phone access on the home network ---------------------------------------------------------------

function PhoneAccess(props: { server: SettingsResponse['server']; onToggle: (next: boolean) => Promise<boolean> }) {
  const { server } = props;
  const link = useLoad<RemoteLink>(() => api<RemoteLink>('/remote/link'));
  const supported = server.lan_access !== undefined;
  const enabled = Boolean(server.lan_access);
  const listening = Boolean(link.data ? link.data.lan_listening : server.lan_listening);
  const address = link.data ? link.data.lan_address : (server.lan_address ?? null);
  // The address to show is the link without its token. (The `port` field is the saved port,
  // which is not the one in use when the server was started with `--port`.)
  const shown = link.data?.lan ? link.data.lan.split('#')[0] : address ? `http://${address}:${link.data?.port ?? server.port}/` : null;
  const reloadLink = link.reload;

  useEffect(() => {
    void reloadLink();
  }, [enabled, reloadLink]);

  if (!supported) {
    return <p className="hint">This server does not offer local network access yet. Update Saraswati to use it from a phone.</p>;
  }

  return (
    <div className="stack" data-testid="lan-card" data-listening={String(listening)}>
      <div className="setting-row">
        <div className="grow">
          <strong>Local network access</strong>
          <p className="hint">
            Makes this PC answer on its home-network address, so a phone on the same Wi-Fi can open Saraswati. The
            access token is still required. The connection is plain HTTP inside your network, so use it on a network
            you trust.
          </p>
        </div>
        <Switch
          checked={enabled}
          onChange={(next) => void props.onToggle(next)}
          label="Local network access"
          testId="lan-access"
        />
      </div>

      {!address && (
        <Banner kind="info" testId="lan-no-address">
          This PC has no home-network address right now. Connect it to Wi-Fi or Ethernet, then open this screen again.
        </Banner>
      )}
      {enabled && !listening && address && (
        <Banner kind="warn" testId="lan-restart">
          <strong>Restart Saraswati for this to take effect.</strong> The server starts listening on the network the
          next time it starts.
        </Banner>
      )}
      {!enabled && listening && (
        <Banner kind="info" testId="lan-stays-on">
          It is listening on the network now and stops the next time Saraswati starts
          {server.lan_access === false ? ' (or it was started with the --lan option).' : '.'}
        </Banner>
      )}

      {listening && (
        <div className="lan">
          <div className="lan-qr">
            {link.data?.lan_qr_svg ? (
              // Shown as an image from a data: address; the SVG is never put into the page as HTML.
              <img
                src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(link.data.lan_qr_svg)}`}
                alt="QR code that opens Saraswati on a phone"
                data-testid="lan-qr"
              />
            ) : (
              <Skeleton height="100%" />
            )}
          </div>
          <div className="lan-text">
            <span className="label">Scan with the phone's camera, or open this address</span>
            <span className="lan-address" data-testid="lan-address">
              {shown ?? 'unknown'}
            </span>
            <span className="hint">
              The code and the copied link carry the access token, so anyone who has them can use Saraswati on your
              network. The address above does not; opened by hand, it asks for the token.
            </span>
            <div className="row-wrap">
              {link.data?.lan && <CopyButton text={link.data.lan} label="Copy link" quiet={false} testId="lan-copy" />}
            </div>
          </div>
        </div>
      )}
      {link.error && <ErrorBanner message={`The phone link could not be read. ${link.error}`} onRetry={() => void link.reload()} />}

      <p className="hint" data-testid="lan-firewall">
        If the phone cannot connect, Windows Firewall is blocking it. Run <code>scripts\admin-lan.ps1</code> (in the
        Saraswati project folder) once from an elevated PowerShell; this page cannot run it for you. On the phone,
        "Add to Home Screen" keeps Saraswati as a full-screen app.
      </p>
    </div>
  );
}

// --- appearance -----------------------------------------------------------------------------------

function Appearance() {
  const ui = useStore(appStore, (s) => s.ui);
  const percent = Math.round(ui.scale * 100);
  const onError = (message: string) => toast(`The look was changed here but not saved. ${message}`, 'bad');
  return (
    <Group title="Appearance">
      <div className="setting-row">
        <div className="grow">
          <strong>Theme</strong>
          <p className="hint">Dark is the default. Light uses ivory surfaces and ink-blue text.</p>
        </div>
        <div className="segmented" role="radiogroup" aria-label="Theme">
          <button type="button" role="radio" aria-checked={ui.theme === 'dark'} onClick={() => setUi({ theme: 'dark' }, onError)} data-testid="theme-dark">
            <IconMoon small className="inline-icon" /> Dark
          </button>
          <button type="button" role="radio" aria-checked={ui.theme === 'light'} onClick={() => setUi({ theme: 'light' }, onError)} data-testid="theme-light">
            <IconSun small className="inline-icon" /> Light
          </button>
        </div>
      </div>
      <div className="setting-block">
        <div className="row">
          <label htmlFor="ui-scale" className="grow">
            <strong>Interface size</strong>
          </label>
          <output className="scale-value num" htmlFor="ui-scale" data-testid="scale-value">
            {percent}%
          </output>
        </div>
        <input
          id="ui-scale"
          type="range"
          className="range"
          min={75}
          max={300}
          step={5}
          value={percent}
          style={{ ['--fill' as string]: `${((percent - 75) / 225) * 100}%` }}
          aria-valuetext={`${percent} percent`}
          data-testid="scale-slider"
          onChange={(event) => setUi({ scale: Number(event.target.value) / 100 }, onError)}
        />
        <div className="scale-stops">
          {SCALE_STOPS.map((stop) => (
            <button
              key={stop}
              type="button"
              className={`btn btn-sm ${percent === stop ? '' : 'btn-quiet'}`}
              onClick={() => setUi({ scale: stop / 100 }, onError)}
              data-testid={`scale-${stop}`}
            >
              {stop}%
            </button>
          ))}
        </div>
        {Math.round(effectiveScale(ui.scale) * 100) < percent && (
          <p className="hint" data-testid="scale-limited">
            On this screen the size is held at {Math.round(effectiveScale(ui.scale) * 100)}% so that everything still
            fits; the setting is kept for wider screens.
          </p>
        )}
        <p className="hint">
          Scales text, spacing and controls together. Around 200% to 300% is comfortable on a television across the
          room; the navigation shrinks to icons and panels stack when space runs out.
        </p>
      </div>
    </Group>
  );
}

// --- providers ------------------------------------------------------------------------------------

function Providers({ providers, onSave }: { providers: ProviderConfig[]; onSave: (providers: ProviderConfig[]) => Promise<boolean> }) {
  const [rows, setRows] = useState(providers);
  const [saving, setSaving] = useState(false);
  const status = useStore(appStore, (s) => s.status);
  const statusError = useStore(appStore, (s) => s.statusError);

  useEffect(() => setRows(providers), [providers]);
  useEffect(() => {
    void refreshStatus();
  }, [providers]);

  const dirty = JSON.stringify(rows) !== JSON.stringify(providers);
  const update = (index: number, change: Partial<ProviderConfig>) =>
    setRows((current) => current.map((row, i) => (i === index ? { ...row, ...change } : row)));

  return (
    <>
      <div className="providers" data-testid="providers">
        {rows.map((row, index) => {
          const live = status?.providers.find((p) => p.name === providers[index]?.name);
          return (
            <div key={index} className="provider">
              <div className="provider-fields">
                <div className="field">
                  <label htmlFor={`prov-name-${index}`}>Name</label>
                  <input id={`prov-name-${index}`} className="input mono" value={row.name} spellCheck={false} onChange={(event) => update(index, { name: event.target.value })} />
                </div>
                <div className="field">
                  <label htmlFor={`prov-kind-${index}`}>Kind</label>
                  <select id={`prov-kind-${index}`} className="select" value={row.kind} onChange={(event) => update(index, { kind: event.target.value })}>
                    <option value="ollama">Ollama</option>
                    <option value="llamacpp">llama.cpp server</option>
                    <option value="openai">OpenAI-compatible</option>
                  </select>
                </div>
                <div className="field provider-url">
                  <label htmlFor={`prov-url-${index}`}>Address</label>
                  <input id={`prov-url-${index}`} className="input mono" value={row.url} spellCheck={false} onChange={(event) => update(index, { url: event.target.value })} />
                </div>
                <button
                  type="button"
                  className="btn btn-quiet btn-icon provider-remove"
                  aria-label={`Remove provider ${row.name}`}
                  onClick={() => setRows((current) => current.filter((_, i) => i !== index))}
                >
                  <IconTrash small />
                </button>
              </div>
              <div className="row-wrap hint" data-testid="provider-status">
                {!status && !statusError && (
                  <>
                    <span className="spinner" /> Checking
                  </>
                )}
                {live && (
                  <>
                    <span className={`dot ${live.reachable ? 'dot-ok' : 'dot-bad'}`} />
                    {live.reachable ? `Answering${live.version ? `, version ${live.version}` : ''}` : 'Not answering'}
                    {row.managed && <span>· started and stopped by Saraswati</span>}
                    {!live.reachable && row.kind === 'llamacpp' && <span>· normal when no llama.cpp model is in use</span>}
                  </>
                )}
                {status && !live && <span>Not checked yet (save first)</span>}
              </div>
            </div>
          );
        })}
      </div>
      {statusError && <p className="hint">Reachability could not be checked. {statusError}</p>}
      <div className="row-wrap">
        <button
          type="button"
          className="btn btn-sm"
          onClick={() => setRows((current) => [...current, { name: '', kind: 'openai', url: 'http://127.0.0.1:8000', managed: false }])}
        >
          <IconPlus small />
          Add a provider
        </button>
        <button
          type="button"
          className="btn btn-sm btn-primary"
          disabled={!dirty || saving}
          data-testid="save-providers"
          onClick={async () => {
            setSaving(true);
            await onSave(rows.map((row) => ({ ...row, name: row.name.trim(), url: row.url.trim() })));
            setSaving(false);
          }}
        >
          {saving && <span className="spinner" />}
          Save providers
        </button>
        {dirty && (
          <button type="button" className="btn btn-sm" onClick={() => setRows(providers)}>
            Discard changes
          </button>
        )}
      </div>
    </>
  );
}

// --- step limit and Ollama --------------------------------------------------------------------------

function StepLimit({ value, onSave }: { value: number; onSave: (steps: number) => Promise<boolean> }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const number = Number(text);
  const valid = Number.isInteger(number) && number >= 1 && number <= 32;
  return (
    <div className="setting-row">
      <div className="grow">
        <label htmlFor="max-steps">
          <strong>Step limit per reply</strong>
        </label>
        <p className="hint">
          How many times a model may call tools and continue before the turn is stopped. Between 1 and 32; a low limit
          keeps a confused model from looping.
        </p>
      </div>
      <div className="row">
        <input
          id="max-steps"
          className="input num"
          style={{ width: '5rem' }}
          inputMode="numeric"
          value={text}
          aria-invalid={!valid}
          data-testid="max-steps"
          onChange={(event) => setText(event.target.value)}
        />
        <button type="button" className="btn btn-sm" disabled={!valid || number === value} onClick={() => void onSave(number)} data-testid="save-steps">
          Save
        </button>
      </div>
    </div>
  );
}

function OllamaRuntimeForm(props: {
  runtime: SettingsResponse['runtime']['ollama'];
  onSave: (runtime: SettingsResponse['runtime']['ollama']) => Promise<boolean>;
}) {
  const [kv, setKv] = useState(props.runtime.kv_cache_type ?? '');
  const [keep, setKeep] = useState(props.runtime.keep_alive);
  useEffect(() => {
    setKv(props.runtime.kv_cache_type ?? '');
    setKeep(props.runtime.keep_alive);
  }, [props.runtime]);
  const dirty = kv !== (props.runtime.kv_cache_type ?? '') || keep !== props.runtime.keep_alive;
  const keepValid = /^-?\d+(\.\d+)?(ms|s|m|h)?$/.test(keep.trim());
  return (
    <>
      <div className="form-grid">
        <div className="field">
          <label htmlFor="kv-cache">KV-cache type</label>
          <select id="kv-cache" className="select" value={kv} onChange={(event) => setKv(event.target.value)} data-testid="kv-cache">
            <option value="">Ollama's default (f16)</option>
            <option value="f16">f16: full precision</option>
            <option value="q8_0">q8_0: about half the memory</option>
            <option value="q4_0">q4_0: about a quarter, lower quality</option>
          </select>
          <span className="hint">A smaller cache leaves room for a longer context on the same card.</span>
        </div>
        <div className="field">
          <label htmlFor="keep-alive">Keep a model loaded for</label>
          <input id="keep-alive" className="input mono" value={keep} aria-invalid={!keepValid} onChange={(event) => setKeep(event.target.value)} data-testid="keep-alive" />
          <span className="hint">After its last use. Examples: 10m, 1h, 0 to unload at once, -1 to keep it loaded.</span>
        </div>
      </div>
      <div className="row">
        <button
          type="button"
          className="btn btn-sm btn-primary"
          disabled={!dirty || !keepValid}
          data-testid="save-ollama"
          onClick={() => void props.onSave({ ...props.runtime, kv_cache_type: kv || null, keep_alive: keep.trim() })}
        >
          Save Ollama settings
        </button>
        <span className="hint">Ollama has to be restarted for these to apply.</span>
      </div>
    </>
  );
}

// --- Hugging Face token ------------------------------------------------------------------------------

function HuggingFaceToken() {
  const status = useLoad<HfTokenStatus>(() => api<HfTokenStatus>('/hf/token'));
  const [value, setValue] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const current = status.data;

  const save = async () => {
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      status.set(await api<HfTokenStatus>('/hf/token', { method: 'PUT', body: { token: value.trim() } }));
      setValue('');
      toast('Hugging Face token saved.');
    } catch (e) {
      setError(describeError(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      const after = await api<HfTokenStatus>('/hf/token', { method: 'DELETE' });
      status.set(after);
      if (after.set) {
        setNote(
          after.source === 'environment'
            ? 'The saved token was removed. One is still set through the HF_TOKEN environment variable.'
            : 'The saved token was removed. One is still set in the project folder\'s .env file.',
        );
      } else {
        toast('Hugging Face token removed.');
      }
    } catch (e) {
      setError(describeError(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <p className="soft" style={{ lineHeight: 1.55 }}>
        Public models need no account. A free read token is only needed for gated repositories, the ones that ask
        you to accept terms first. Nothing is ever uploaded.
      </p>
      {status.error && <ErrorBanner message={`The token status could not be read. ${status.error}`} onRetry={() => void status.reload()} />}
      <div className="row-wrap" data-testid="hf-token-status" data-set={current ? String(current.set) : 'unknown'}>
        {!current && !status.error && <span className="spinner" />}
        {current && (
          <>
            <span className={`dot ${current.set ? 'dot-ok' : ''}`} />
            <span>
              {!current.set
                ? 'No token is saved.'
                : current.source === 'environment'
                  ? 'A token is set through the HF_TOKEN environment variable.'
                  : 'A token is saved on this computer.'}
            </span>
            <span className="hint">It is never shown again and never sent anywhere but huggingface.co.</span>
          </>
        )}
      </div>
      <form
        className="hf-token-form"
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <div className="field grow">
          <label htmlFor="hf-token">{current?.set ? 'Replace the token' : 'Read token'}</label>
          <input
            id="hf-token"
            type="password"
            className="input mono"
            autoComplete="off"
            spellCheck={false}
            placeholder="hf_..."
            value={value}
            data-testid="hf-token-input"
            onChange={(event) => setValue(event.target.value)}
          />
        </div>
        <button type="submit" className="btn btn-primary" disabled={busy || !value.trim()} data-testid="hf-token-save">
          {busy && <span className="spinner" />}
          Save token
        </button>
        <button
          type="button"
          className="btn"
          disabled={busy || !current?.set || current.source === 'environment'}
          onClick={() => void remove()}
          data-testid="hf-token-remove"
        >
          Remove
        </button>
      </form>
      <p className="hint">
        Make one at huggingface.co under Settings, Access Tokens, with the "Read" role.
        {current?.source === 'environment' ? ' The one from the environment variable cannot be removed here.' : ''}
      </p>
      {error && <ErrorBanner message={`The token was not changed. ${error}`} />}
      {note && <Banner kind="info">{note}</Banner>}
    </>
  );
}

// --- presets --------------------------------------------------------------------------------------

function Presets({ presets, onSave }: { presets: Preset[]; onSave: (presets: Preset[]) => Promise<boolean> }) {
  const [rows, setRows] = useState(presets);
  const [saving, setSaving] = useState(false);
  useEffect(() => setRows(presets), [presets]);
  const dirty = JSON.stringify(rows) !== JSON.stringify(presets);
  const update = (index: number, change: Partial<Preset>) =>
    setRows((current) => current.map((row, i) => (i === index ? { ...row, ...change } : row)));
  return (
    <>
      <div className="presets" data-testid="presets">
        {rows.map((row, index) => (
          <div key={index} className="preset">
            <div className="row">
              <input
                className="input"
                style={{ maxWidth: '14rem' }}
                value={row.name}
                placeholder="Name"
                aria-label={`Preset ${index + 1} name`}
                onChange={(event) => update(index, { name: event.target.value })}
              />
              <span className="grow" />
              <button type="button" className="btn btn-sm btn-quiet" onClick={() => setRows((current) => current.filter((_, i) => i !== index))}>
                <IconTrash small />
                Remove
              </button>
            </div>
            <textarea
              className="textarea"
              rows={2}
              value={row.prompt}
              placeholder="Instructions added to the system prompt. Leave empty for none."
              aria-label={`Preset ${row.name || index + 1} instructions`}
              onChange={(event) => update(index, { prompt: event.target.value })}
            />
          </div>
        ))}
      </div>
      <div className="row-wrap">
        <button type="button" className="btn btn-sm" onClick={() => setRows((current) => [...current, { name: '', prompt: '' }])}>
          <IconPlus small />
          Add a preset
        </button>
        <button
          type="button"
          className="btn btn-sm btn-primary"
          disabled={!dirty || saving || rows.some((r) => !r.name.trim())}
          onClick={async () => {
            setSaving(true);
            await onSave(rows.map((r) => ({ name: r.name.trim(), prompt: r.prompt })));
            setSaving(false);
          }}
        >
          Save presets
        </button>
        {dirty && (
          <button type="button" className="btn btn-sm" onClick={() => setRows(presets)}>
            Discard changes
          </button>
        )}
      </div>
    </>
  );
}

function Forget({ version }: { version: string | null }) {
  const [asking, setAsking] = useState(false);
  return (
    <div className="setting-row">
      <div className="grow">
        <strong>Access token</strong>
        <p className="hint">
          Kept in this browser so you are not asked again. Forgetting it signs this browser out; the address printed by{' '}
          <code>saraswati serve</code> signs it back in.
          {version ? ` Server version ${version}.` : ''}
        </p>
      </div>
      <button type="button" className="btn btn-sm" onClick={() => setAsking(true)} data-testid="forget-token">
        Forget token
      </button>
      {asking && (
        <ConfirmDialog title="Forget the access token?" confirm="Forget token" onClose={() => setAsking(false)} onConfirm={() => setToken(null)}>
          <p>This browser will ask for the token again. Conversations and settings are not touched.</p>
        </ConfirmDialog>
      )}
    </div>
  );
}
