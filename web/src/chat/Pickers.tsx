import { useCallback, useEffect, useRef, useState } from 'react';
import { appStore, liveStore, navigate, refreshModels } from '../lib/app';
import { api, describeError } from '../lib/api';
import { tokens } from '../lib/format';
import { useStore } from '../lib/store';
import type { InstalledModel, Preset, SettingsResponse, ToolInfo, ToolsResponse } from '../lib/types';
import { IconChevron, IconEye, IconModels, IconStar, IconTools } from '../ui/icons';
import { ErrorBanner, FitBadge, ModelLabel, Popover, SkeletonRows, Switch } from '../ui/primitives';

// --- model picker ---------------------------------------------------------------------------------

export function ModelPicker(props: {
  value: string | null;
  onChange: (name: string) => void;
  think: boolean | undefined;
  onThink: (value: boolean | null) => void;
  disabled?: boolean;
  compact?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const models = useStore(appStore, (s) => s.models);
  const loadedNames = useStore(liveStore, (s) => s.live?.loaded);
  const isLoaded = (m: InstalledModel) => (loadedNames ? loadedNames.some((l) => l.name === m.name) : m.loaded);

  const name = props.value ?? models?.default_model ?? null;
  const current = models?.installed.find((m) => m.name === name) ?? null;

  return (
    <>
      <button
        ref={anchor}
        type="button"
        className="btn pickbtn"
        aria-haspopup="dialog"
        aria-expanded={open}
        disabled={props.disabled}
        data-testid="model-picker"
        title="Model for this conversation"
        onClick={() => setOpen((v) => !v)}
      >
        <IconModels small />
        <span className="truncate" data-testid="model-current">
          {name ?? (models ? 'No model' : 'Loading models')}
        </span>
        {current?.label && <ModelLabel label={current.label} />}
        {current && !props.compact && <FitBadge fit={current.fit} />}
        {current && isLoaded(current) && <span className="dot dot-ok" title="Loaded in memory" />}
        <IconChevron small />
      </button>
      <Popover open={open} anchor={anchor} onClose={() => setOpen(false)} label="Choose a model" width="26rem" testId="model-menu">
        <ModelMenu
          value={props.value}
          onChange={props.onChange}
          think={props.think}
          onThink={props.onThink}
          onDone={() => {
            setOpen(false);
            anchor.current?.focus();
          }}
        />
      </Popover>
    </>
  );
}

/** The list of installed models and the thinking switch: in a popover, or in the phone's options sheet. */
export function ModelMenu(props: {
  value: string | null;
  onChange: (name: string) => void;
  think: boolean | undefined;
  onThink: (value: boolean | null) => void;
  onDone: () => void;
}) {
  const models = useStore(appStore, (s) => s.models);
  const error = useStore(appStore, (s) => s.modelsError);
  const loadedNames = useStore(liveStore, (s) => s.live?.loaded);
  const isLoaded = (m: InstalledModel) => (loadedNames ? loadedNames.some((l) => l.name === m.name) : m.loaded);
  const name = props.value ?? models?.default_model ?? null;
  const current = models?.installed.find((m) => m.name === name) ?? null;
  return (
    <>
      <div className="menu-label">Installed models</div>
      {!models && !error && (
        <div style={{ padding: '0.5rem' }}>
          <SkeletonRows rows={3} />
        </div>
      )}
      {error && !models && (
        <div style={{ padding: '0.5rem' }}>
          <ErrorBanner message={error} onRetry={() => void refreshModels()} />
        </div>
      )}
      {models && models.installed.length === 0 && (
        <div className="hint" style={{ padding: '0.5rem' }}>
          {models.runtime_reachable
            ? 'No models are installed yet. Pull one from the Models screen.'
            : 'Ollama is not answering, so its models cannot be listed. Start it, then reload.'}
        </div>
      )}
      <div role="listbox" aria-label="Installed models">
        {models?.installed.map((model) => (
          <button
            key={model.name}
            type="button"
            role="option"
            aria-selected={model.name === name}
            className="menu-item model-option"
            data-testid="model-option"
            data-model={model.name}
            data-autofocus={model.name === name ? true : undefined}
            onClick={() => {
              props.onChange(model.name);
              props.onDone();
            }}
          >
            <span className="model-option-main">
              <span className="row">
                <span className="mono truncate">{model.name}</span>
                <ModelLabel label={model.label} />
                {model.default && (
                  <span className="badge" title="Default model">
                    <IconStar small /> default
                  </span>
                )}
              </span>
              <span className="model-option-meta muted">
                {[
                  model.title,
                  model.parameter_size,
                  model.quantization,
                  model.num_ctx ? `${tokens(model.num_ctx)} context` : null,
                  model.role,
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </span>
            </span>
            <span className="model-option-side">
              <FitBadge fit={model.fit} />
              <span className="row muted model-option-flags">
                {model.vision && (
                  <span title="Reads images" className="row">
                    <IconEye small />
                  </span>
                )}
                {model.tools && (
                  <span title="Can call tools" className="row">
                    <IconTools small />
                  </span>
                )}
                <span className="row" data-testid="model-loaded" data-loaded={isLoaded(model)}>
                  <span className={`dot ${isLoaded(model) ? 'dot-ok' : ''}`} />
                  {isLoaded(model) ? 'loaded' : 'not loaded'}
                </span>
              </span>
            </span>
          </button>
        ))}
      </div>
      {(current?.capabilities?.includes('thinking') || current?.thinking_optional) && (
        <>
          <div className="menu-sep" />
          <div className="menu-label">Thinking for this conversation</div>
          <div className="segmented" role="radiogroup" aria-label="Thinking">
            {(
              [
                ['Model default', null],
                ['On', true],
                ['Off', false],
              ] as const
            ).map(([label, value]) => (
              <button
                key={label}
                type="button"
                role="radio"
                aria-checked={(props.think ?? null) === value}
                data-testid={`think-${value === null ? 'default' : value ? 'on' : 'off'}`}
                onClick={() => props.onThink(value)}
              >
                {label}
              </button>
            ))}
          </div>
        </>
      )}
      <div className="menu-sep" />
      <button
        type="button"
        className="menu-item"
        onClick={() => {
          props.onDone();
          navigate('models');
        }}
      >
        <IconModels small />
        Manage models
      </button>
    </>
  );
}

// --- system prompt presets ------------------------------------------------------------------------

let presetCache: Preset[] | null = null;
export function forgetPresets(): void {
  presetCache = null;
}

/** Loads the presets once and shares them between the picker button and the menu. */
function usePresets(): { presets: Preset[] | null; error: string | null; load: () => void } {
  const [presets, setPresets] = useState<Preset[] | null>(presetCache);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => {
    setError(null);
    api<SettingsResponse>('/settings')
      .then((settings) => {
        presetCache = settings.presets;
        setPresets(settings.presets);
      })
      .catch((e: unknown) => setError(describeError(e)));
  }, []);
  useEffect(() => {
    if (!presetCache) load();
  }, [load]);
  return { presets, error, load };
}

function presetName(presets: Preset[] | null, value: string | null): { name: string; match: Preset | undefined } {
  const prompt = (value ?? '').trim();
  const match = presets?.find((p) => p.prompt.trim() === prompt);
  return { name: match ? match.name : prompt ? 'Custom' : 'Default', match };
}

export function PresetMenu(props: { value: string | null; onChange: (prompt: string | null) => void; onDone: () => void }) {
  const { presets, error, load } = usePresets();
  const [custom, setCustom] = useState(props.value ?? '');
  useEffect(() => setCustom(props.value ?? ''), [props.value]);
  const prompt = (props.value ?? '').trim();
  const { match } = presetName(presets, props.value);
  return (
    <>
      <div className="menu-label">System prompt presets</div>
      {!presets && !error && (
        <div style={{ padding: '0.5rem' }}>
          <SkeletonRows rows={3} />
        </div>
      )}
      {error && (
        <div style={{ padding: '0.5rem' }}>
          <ErrorBanner message={error} onRetry={load} />
        </div>
      )}
      {presets?.map((preset) => (
        <button
          key={preset.name}
          type="button"
          role="menuitemradio"
          aria-checked={match?.name === preset.name}
          className="menu-item preset-option"
          data-testid="preset-option"
          onClick={() => {
            props.onChange(preset.prompt.trim() ? preset.prompt : null);
            props.onDone();
          }}
        >
          <span>{preset.name}</span>
          <span className="muted preset-text">{preset.prompt || 'No extra instructions.'}</span>
        </button>
      ))}
      <div className="menu-sep" />
      <div className="field" style={{ padding: '0.3125rem 0.5rem 0.5rem' }}>
        <label htmlFor="custom-prompt">Custom instructions</label>
        <textarea
          id="custom-prompt"
          className="textarea"
          rows={3}
          value={custom}
          placeholder="Write your own system prompt for this conversation"
          onChange={(event) => setCustom(event.target.value)}
        />
        <div className="row" style={{ justifyContent: 'flex-end' }}>
          <button
            type="button"
            className="btn btn-sm"
            disabled={custom.trim() === prompt}
            onClick={() => {
              props.onChange(custom.trim() ? custom.trim() : null);
              props.onDone();
            }}
          >
            Use these instructions
          </button>
        </div>
      </div>
    </>
  );
}

export function PresetPicker(props: {
  value: string | null;
  onChange: (prompt: string | null) => void;
  disabled?: boolean;
  compact?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const { presets } = usePresets();
  const { name } = presetName(presets, props.value);

  return (
    <>
      <button
        ref={anchor}
        type="button"
        className="btn pickbtn"
        aria-haspopup="dialog"
        aria-expanded={open}
        disabled={props.disabled}
        data-testid="preset-picker"
        title="System prompt for this conversation"
        onClick={() => setOpen((v) => !v)}
      >
        {!props.compact && <span className="muted">Prompt</span>}
        <span className="truncate">{name}</span>
        <IconChevron small />
      </button>
      <Popover open={open} anchor={anchor} onClose={() => setOpen(false)} label="System prompt" width="24rem" align="end">
        <PresetMenu
          value={props.value}
          onChange={props.onChange}
          onDone={() => {
            setOpen(false);
            anchor.current?.focus();
          }}
        />
      </Popover>
    </>
  );
}

// --- tool sets ------------------------------------------------------------------------------------

const SET_NOTES: Record<string, string> = {
  files: 'Read, list and search the allowed folders; write in the workspace (asks first).',
  shell: 'Start one program from your allowed list, with plain arguments, in the workspace (asks first).',
  web: 'Fetch public web pages and open links or apps (asks first).',
  system: 'Report GPU memory, RAM and loaded models.',
  apps: 'List installed applications; start one, with an address or a file if asked (asks first).',
  'mcp:sauron': 'The Sauron launcher: search it and run its actions (each asks first).',
};

let toolsCache: ToolsResponse | null = null;
export function forgetToolSets(): void {
  toolsCache = null;
}

export function parseSets(value: string | null | undefined, fallback: string): string[] {
  const text = value ?? fallback;
  return text
    .split(',')
    .map((s) => s.trim())
    .filter((s) => s && s !== 'none');
}

/** Loads the tool list (again each time a menu opens, so new MCP tools show up). */
export function useToolSets(value: string | null, refresh: boolean) {
  const [data, setData] = useState<ToolsResponse | null>(toolsCache);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => {
    setError(null);
    api<ToolsResponse>('/tools')
      .then((tools) => {
        toolsCache = tools;
        setData(tools);
      })
      .catch((e: unknown) => setError(describeError(e)));
  }, []);
  useEffect(() => {
    if (!toolsCache || refresh) load();
  }, [load, refresh]);
  const active = parseSets(value, data?.default_sets ?? 'files,system');
  const all = active.includes('all');
  const isOn = (set: string) => all || active.includes(set) || (active.includes('mcp') && set.startsWith('mcp:'));
  const count = data ? data.sets.filter(isOn).length : active.length;
  return { data, error, load, isOn, count };
}

export function ToolSetMenu(props: { value: string | null; onChange: (sets: string) => void; modelHasTools: boolean }) {
  const { data, error, load, isOn } = useToolSets(props.value, true);
  const toggle = (set: string, on: boolean) => {
    const sets = data?.sets ?? [];
    const next = sets.filter((s) => (s === set ? on : isOn(s)));
    props.onChange(next.length ? next.join(',') : 'none');
  };
  const toolsOf = (set: string): ToolInfo[] => data?.tools.filter((t) => t.set === set) ?? [];
  return (
    <>
      <div className="menu-label">Tool sets for this conversation</div>
      {!props.modelHasTools && (
        <div className="hint" style={{ padding: '0 0.5625rem 0.375rem' }}>
          The chosen model does not support tool calls, so these have no effect with it.
        </div>
      )}
      {!data && !error && (
        <div style={{ padding: '0.5rem' }}>
          <SkeletonRows rows={3} />
        </div>
      )}
      {error && (
        <div style={{ padding: '0.5rem' }}>
          <ErrorBanner message={error} onRetry={load} />
        </div>
      )}
      {data?.sets.map((set) => (
        <div key={set} className="toolset-row">
          <div className="grow">
            <div className="row">
              <strong className="mono">{set}</strong>
              <span className="muted num">{toolsOf(set).length} tools</span>
            </div>
            <div className="hint">
              {SET_NOTES[set] ??
                toolsOf(set)
                  .map((t) => t.name)
                  .join(', ')}
            </div>
          </div>
          <Switch
            checked={isOn(set)}
            onChange={(on) => toggle(set, on)}
            label={`Tool set ${set}`}
            testId={`toolset-${set}`}
          />
        </div>
      ))}
      <div className="menu-sep" />
      <div className="hint" style={{ padding: '0.25rem 0.5625rem 0.375rem' }}>
        Fewer tools make small models more reliable. Permissions are set on the Tools screen.
      </div>
    </>
  );
}

export function ToolSetPicker(props: {
  value: string | null;
  onChange: (sets: string) => void;
  disabled?: boolean;
  modelHasTools: boolean;
  compact?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const { count } = useToolSets(props.value, false);

  return (
    <>
      <button
        ref={anchor}
        type="button"
        className="btn pickbtn"
        aria-haspopup="dialog"
        aria-expanded={open}
        disabled={props.disabled}
        data-testid="tools-picker"
        title="Tool sets for this conversation"
        onClick={() => setOpen((v) => !v)}
      >
        <IconTools small />
        {!props.compact && <span className="muted">Tools</span>}
        <span className="num">{count === 0 ? 'off' : count}</span>
        <IconChevron small />
      </button>
      <Popover open={open} anchor={anchor} onClose={() => setOpen(false)} label="Tool sets" width="25rem" align="end">
        <ToolSetMenu value={props.value} onChange={props.onChange} modelHasTools={props.modelHasTools} />
      </Popover>
    </>
  );
}
