import { useMemo, useState, type ReactNode } from 'react';
import { api, describeError } from '../lib/api';
import { appStore, findModel, liveStore, refreshLive, refreshModels, useLive } from '../lib/app';
import { dateTime, gb, percent, plural, tokens, until } from '../lib/format';
import { useStore } from '../lib/store';
import type { GpuProcess, MachineReport } from '../lib/types';
import { IconRefresh } from '../ui/icons';
import { Banner, ErrorBanner, ModelLabel, Skeleton, SkeletonRows, Sparkline, toast, useLoad } from '../ui/primitives';

const HEADROOM = 0.85;

function shortCpu(model: string): string {
  return model.replace(/\s+\d+-Core Processor/i, '').replace(/\(R\)|\(TM\)/g, '').trim();
}

function shortGpu(name: string): string {
  return name.replace(/^NVIDIA\s+/i, '').replace(/\(TM\)|\(R\)/g, '').trim();
}

/** One sentence a person can read from across the room. */
function summarize(report: MachineReport): string {
  const gpu = report.gpus.find((g) => g.vram_total_bytes != null);
  const ram = gb(report.memory.total_bytes, 0);
  const cores = report.cpu.physical_cores ?? report.cpu.logical_cores;
  const cpu = `${shortCpu(report.cpu.model)} with ${cores} cores and ${ram} of memory`;
  if (!gpu || gpu.vram_total_bytes == null) {
    return `${cpu}. No graphics card with readable memory was found, so models run on the processor and will be slow.`;
  }
  const usable = (gpu.vram_total_bytes / 1e9) * HEADROOM;
  return `${cpu}, and a ${shortGpu(gpu.name)} with ${gb(gpu.vram_total_bytes)} of its own. With nothing else using the card, models that need up to about ${Math.floor(usable)} GB run entirely on it.`;
}

/** Why the figures look larger than the label on the box, using this machine's own numbers. */
function unitsExample(report: MachineReport | null): string {
  const nominal = (bytes: number) => Math.round(bytes / 2 ** 30);
  const vram = report?.gpus.find((g) => g.vram_total_bytes != null)?.vram_total_bytes;
  const parts: string[] = [];
  if (vram) parts.push(`a "${nominal(vram)} GB" graphics card reads ${gb(vram)}`);
  if (report) parts.push(`${nominal(report.memory.total_bytes)} GB of memory reads ${gb(report.memory.total_bytes)}`);
  if (!parts.length) return 'That is why a "16 GB" graphics card reads about 17 GB.';
  return `That is why ${parts.join(' and ')}.`;
}

export function MachineScreen() {
  const report = useLoad<MachineReport>(() => api<MachineReport>('/machine'));
  const live = useStore(liveStore, (s) => s.live);
  const liveError = useStore(liveStore, (s) => s.error);
  const history = useStore(liveStore, (s) => s.history);
  const [unloading, setUnloading] = useState(false);
  const models = useStore(appStore, (s) => s.models);
  useLive(2000);

  const gpu = live?.gpus.find((g) => g.vram_total_bytes != null) ?? null;
  const ramUsed = live ? live.ram.total_bytes - live.ram.available_bytes : null;
  const loaded = live?.loaded ?? [];

  const unloadAll = async () => {
    setUnloading(true);
    try {
      const result = await api<{ unloaded: string[] }>('/machine/unload-all', { body: {} });
      toast(result.unloaded.length ? `Unloaded ${result.unloaded.join(', ')}.` : 'Nothing was loaded.');
      await refreshLive();
      void refreshModels();
    } catch (error) {
      toast(`Could not unload the models. ${describeError(error)}`, 'bad');
    } finally {
      setUnloading(false);
    }
  };

  return (
    <div className="screen" data-testid="machine-screen">
      <div className="screen-inner">
        <header className="screen-head">
          <div>
            <h1 className="screen-title">Machine</h1>
            <p className="screen-lead" data-testid="machine-summary">
              {report.data ? summarize(report.data) : report.error ? 'The hardware report is not available.' : <Skeleton width="34rem" />}
            </p>
          </div>
          <button type="button" className="btn" onClick={() => void report.reload()} disabled={report.loading}>
            {report.loading ? <span className="spinner" /> : <IconRefresh small />}
            Measure again
          </button>
        </header>

        {liveError && !live && (
          <ErrorBanner message={`Live readings are not available. ${liveError}`} onRetry={() => void refreshLive()} />
        )}

        <section className="section" aria-labelledby="live-title">
          <div className="section-head">
            <h2 className="section-title" id="live-title">
              Right now
            </h2>
            <span className="section-note">
              {liveError && live ? 'Readings paused: the server is not answering' : 'Updated every 2 seconds'}
            </span>
          </div>
          <div className="grid-4">
            <Tile
              label="GPU memory"
              testId="tile-vram"
              value={gpu?.vram_used_bytes != null ? gb(gpu.vram_used_bytes) : null}
              sub={gpu?.vram_total_bytes != null ? `of ${gb(gpu.vram_total_bytes)}` : 'no reading'}
              share={gpu?.vram_used_bytes != null && gpu.vram_total_bytes ? (gpu.vram_used_bytes / gpu.vram_total_bytes) * 100 : null}
              history={history.vram}
              max={gpu?.vram_total_bytes != null ? gpu.vram_total_bytes / 1e9 : undefined}
              ready={Boolean(live)}
            />
            <Tile
              label="GPU activity"
              testId="tile-gpu"
              value={gpu?.utilization_percent != null ? percent(gpu.utilization_percent) : null}
              sub={[
                gpu?.temperature_c != null ? `${Math.round(gpu.temperature_c)} °C` : null,
                gpu?.power_watts != null ? `${Math.round(gpu.power_watts)} W` : null,
              ]
                .filter(Boolean)
                .join(' · ') || 'no reading'}
              share={gpu?.utilization_percent ?? null}
              history={history.gpu}
              max={100}
              ready={Boolean(live)}
            />
            <Tile
              label="System memory"
              testId="tile-ram"
              value={ramUsed != null ? gb(ramUsed) : null}
              sub={live ? `of ${gb(live.ram.total_bytes)}` : ''}
              share={live && ramUsed != null ? (ramUsed / live.ram.total_bytes) * 100 : null}
              history={history.ram}
              max={live ? live.ram.total_bytes / 1e9 : undefined}
              ready={Boolean(live)}
            />
            <Tile
              label="Processor"
              testId="tile-cpu"
              value={live ? percent(live.cpu_percent) : null}
              sub={report.data ? `${report.data.cpu.logical_cores} threads` : ''}
              share={live?.cpu_percent ?? null}
              history={history.cpu}
              max={100}
              ready={Boolean(live)}
            />
          </div>
        </section>

        <div className="grid-2">
          <section className="section" aria-labelledby="loaded-title">
            <div className="section-head">
              <h2 className="section-title" id="loaded-title">
                Loaded models
              </h2>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => void unloadAll()}
                disabled={unloading || loaded.length === 0}
                data-testid="unload-all"
              >
                {unloading && <span className="spinner" />}
                Unload all
              </button>
            </div>
            <div className="card card-pad" data-testid="loaded-models">
              {!live ? (
                <SkeletonRows rows={2} />
              ) : loaded.length === 0 ? (
                <div className="empty-card">
                  <strong>Nothing is loaded</strong>
                  <span>A model loads when you send it a message, and unloads after it has been idle for a while.</span>
                </div>
              ) : (
                <ul className="plain-list">
                  {loaded.map((model) => (
                    <li key={`${model.provider}:${model.name}`} className="loaded-row">
                      <div className="row">
                        <span className="dot dot-ok" />
                        <strong className="mono break">{model.name}</strong>
                        <ModelLabel label={findModel(models, model.name)?.label} />
                      </div>
                      <div className="row-wrap muted num">
                        {model.size_vram_bytes != null ? (
                          <span>{gb(model.size_vram_bytes)} on the GPU</span>
                        ) : (
                          model.size_bytes != null && <span>{gb(model.size_bytes)}</span>
                        )}
                        {model.gpu_percent != null && <span>{model.gpu_percent}% on GPU</span>}
                        {model.context_length != null && <span>{tokens(model.context_length)} context</span>}
                        <span>{model.provider}</span>
                        {until(model.expires_at) && <span>{until(model.expires_at)}</span>}
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </section>

          <section className="section" aria-labelledby="users-title">
            <div className="section-head">
              <h2 className="section-title" id="users-title">
                Other programs using the GPU
              </h2>
              {live && <span className="section-note">{plural(live.gpu_processes.length, 'process', 'processes')}</span>}
            </div>
            <div className="card card-pad" data-testid="gpu-users">
              {!live ? <SkeletonRows rows={3} /> : <GpuUsers processes={live.gpu_processes} />}
            </div>
          </section>
        </div>

        <section className="section" aria-labelledby="hardware-title">
          <div className="section-head">
            <h2 className="section-title" id="hardware-title">
              Hardware
            </h2>
            {report.data && <span className="section-note">Measured {dateTime(report.data.collected_at)}</span>}
          </div>
          <p className="hint" data-testid="units-note">
            Sizes here are decimal gigabytes (1 GB = 1,000,000,000 bytes), the unit model pages use for file sizes.{' '}
            {unitsExample(report.data)}
          </p>
          {report.error && <ErrorBanner message={`The hardware report could not be read. ${report.error}`} onRetry={() => void report.reload()} />}
          {!report.data && !report.error && (
            <div className="grid-2">
              {[0, 1, 2, 3].map((i) => (
                <div key={i} className="card card-pad">
                  <SkeletonRows rows={4} />
                </div>
              ))}
            </div>
          )}
          {report.data && <Hardware report={report.data} />}
        </section>
      </div>
    </div>
  );
}

function Tile(props: {
  label: string;
  value: string | null;
  sub: string;
  share: number | null;
  history: number[];
  max?: number;
  ready: boolean;
  testId: string;
}) {
  const tone = props.share != null && props.share > 92 ? 'bad' : props.share != null && props.share > 80 ? 'warn' : 'accent';
  return (
    <div className="card tile" data-testid={props.testId}>
      <div className="eyebrow">{props.label}</div>
      <div className="tile-value num">
        {props.ready ? (props.value ?? 'n/a') : <Skeleton width="5rem" height="1.75rem" />}
        <span className="tile-sub">{props.ready ? props.sub : ''}</span>
      </div>
      <div className="meter" role="img" aria-label={props.share != null ? `${Math.round(props.share)} percent` : 'no reading'}>
        <span className={tone} style={{ width: `${Math.max(0, Math.min(100, props.share ?? 0))}%` }} />
      </div>
      <Sparkline values={props.history} max={props.max} label={`${props.label} over the last few minutes`} />
    </div>
  );
}

function GpuUsers({ processes }: { processes: GpuProcess[] }) {
  const groups = useMemo(() => {
    const map = new Map<string, { name: string; count: number; bytes: number | null; kinds: Set<string> }>();
    for (const p of processes) {
      const entry = map.get(p.name) ?? { name: p.name, count: 0, bytes: null, kinds: new Set<string>() };
      entry.count += 1;
      if (p.used_bytes != null) entry.bytes = (entry.bytes ?? 0) + p.used_bytes;
      entry.kinds.add(p.kind);
      map.set(p.name, entry);
    }
    return [...map.values()].sort((a, b) => (b.bytes ?? 0) - (a.bytes ?? 0) || a.name.localeCompare(b.name));
  }, [processes]);

  if (!groups.length) {
    return (
      <div className="empty-card">
        <strong>No other programs are on the GPU</strong>
        <span>All of its memory is available to models.</span>
      </div>
    );
  }
  const unknown = groups.every((g) => g.bytes == null);
  return (
    <>
      <ul className="chips">
        {groups.map((g) => (
          <li key={g.name} className="chip" title={[...g.kinds].join(', ')}>
            <span className={[...g.kinds].some((k) => k === 'compute') ? 'chip-strong' : ''}>{g.name.replace(/\.exe$/i, '')}</span>
            {g.count > 1 && <span className="muted num">×{g.count}</span>}
            {g.bytes != null && <span className="muted num">{gb(g.bytes)}</span>}
          </li>
        ))}
      </ul>
      {unknown && (
        <p className="hint" style={{ marginTop: '0.75rem' }}>
          Windows does not report how much GPU memory each program holds; the total is in the tile above.
        </p>
      )}
    </>
  );
}

function Hardware({ report }: { report: MachineReport }) {
  return (
    <>
      {report.warnings.length > 0 && (
        <Banner kind="warn">
          Some things could not be measured:
          <ul className="warn-list">
            {report.warnings.map((w) => (
              <li key={w}>{w}</li>
            ))}
          </ul>
        </Banner>
      )}
      <div className="grid-2">
        <HardwareCard title="Graphics">
          {report.gpus.length === 0 && <p className="muted">No graphics adapter was found.</p>}
          {report.gpus.map((g) => (
            <div key={g.index} className="hw-block">
              <strong>{g.name}</strong>
              <dl className="kv">
                <dt>Memory</dt>
                <dd className="num">{g.vram_total_bytes != null ? gb(g.vram_total_bytes) : 'shared with the system (not measured)'}</dd>
                {g.driver_version && (
                  <>
                    <dt>Driver</dt>
                    <dd className="num">{g.driver_version}</dd>
                  </>
                )}
                {g.cuda_version && (
                  <>
                    <dt>CUDA</dt>
                    <dd className="num">
                      {g.cuda_version}
                      {g.compute_capability ? `, compute capability ${g.compute_capability}` : ''}
                    </dd>
                  </>
                )}
                <dt>Read through</dt>
                <dd>{g.source === 'nvml' ? 'NVIDIA management library' : 'the operating system'}</dd>
              </dl>
            </div>
          ))}
        </HardwareCard>

        <HardwareCard title="Processor">
          <strong>{report.cpu.model}</strong>
          <dl className="kv">
            <dt>Cores</dt>
            <dd className="num">
              {report.cpu.physical_cores ?? 'unknown'} physical, {report.cpu.logical_cores} threads
            </dd>
            {report.cpu.frequency_mhz != null && (
              <>
                <dt>Clock</dt>
                <dd className="num">{(report.cpu.frequency_mhz / 1000).toFixed(1)} GHz</dd>
              </>
            )}
            <dt>Vector maths</dt>
            <dd>{[report.cpu.avx2 ? 'AVX2' : null, report.cpu.avx512 ? 'AVX-512' : null].filter(Boolean).join(', ') || 'neither AVX2 nor AVX-512'}</dd>
          </dl>
        </HardwareCard>

        <HardwareCard title="Memory">
          <strong className="num">{gb(report.memory.total_bytes)} installed</strong>
          <dl className="kv">
            <dt>Modules</dt>
            <dd>
              {report.memory.modules.length === 0
                ? 'not readable'
                : report.memory.modules.map((m, i) => (
                    <div key={i} className="num">
                      {m.capacity_bytes != null ? `${Math.round(m.capacity_bytes / 2 ** 30)} GB` : 'unknown size'}
                      {m.configured_speed ? ` at ${m.configured_speed} MHz` : ''}
                      {m.part_number ? <span className="muted"> · {m.part_number.trim()}</span> : null}
                    </div>
                  ))}
            </dd>
          </dl>
        </HardwareCard>

        <HardwareCard title="System">
          <strong>{report.os.version || report.os.name}</strong>
          <dl className="kv">
            <dt>Build</dt>
            <dd className="num">{report.os.kernel}</dd>
            <dt>Architecture</dt>
            <dd>{report.os.arch}</dd>
            <dt>Desktop</dt>
            <dd>{report.os.graphical ? 'yes' : 'no (headless)'}</dd>
          </dl>
        </HardwareCard>
      </div>

      <HardwareCard title="Storage">
        <div className="disk-list">
          {report.disks.map((d) => {
            const used = d.total_bytes - d.free_bytes;
            const share = d.total_bytes ? (used / d.total_bytes) * 100 : 0;
            return (
              <div key={d.mount} className="disk">
                <div className="row">
                  <strong className="mono">{d.mount}</strong>
                  {d.name && <span className="soft">{d.name}</span>}
                  <span className="muted">
                    {d.kind} · {d.file_system}
                  </span>
                  {d.holds_models && <span className="badge badge-info">models are stored here</span>}
                  <span className="grow" />
                  <span className="num soft">
                    {gb(d.free_bytes, 0)} free of {gb(d.total_bytes, 0)}
                  </span>
                </div>
                <div className="meter" role="img" aria-label={`${Math.round(share)} percent used`}>
                  <span className={share > 92 ? 'bad' : share > 80 ? 'warn' : ''} style={{ width: `${share}%` }} />
                </div>
              </div>
            );
          })}
        </div>
        {report.physical_disks.length > 0 && (
          <p className="hint">
            Drives:{' '}
            {report.physical_disks
              .map((p) => `${p.name.trim()} (${[p.media, p.bus, p.size_bytes != null ? gb(p.size_bytes, 0) : null].filter(Boolean).join(', ')})`)
              .join('; ')}
            .
          </p>
        )}
      </HardwareCard>
    </>
  );
}

function HardwareCard({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="card card-pad hw-card">
      <div className="eyebrow">{title}</div>
      {children}
    </div>
  );
}
