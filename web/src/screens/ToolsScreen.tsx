import { useEffect, useMemo, useRef, useState } from 'react';
import { forgetToolSets } from '../chat/Pickers';
import { forgetToolsCache } from '../chat/chatStore';
import { api, describeError } from '../lib/api';
import { navigate } from '../lib/app';
import { compactJson, dateTime, plural } from '../lib/format';
import type { AuditEntry, Conversation, McpStatus, Policy, ToolInfo, ToolsResponse } from '../lib/types';
import { IconChevronRight, IconFolder, IconLock, IconPlug, IconPlus, IconRefresh, IconSearch, IconX } from '../ui/icons';
import { Banner, ErrorBanner, SkeletonRows, Switch, toast, useLoad } from '../ui/primitives';

const TIER_TEXT: Record<string, { label: string; cls: string; note: string }> = {
  auto: { label: 'runs without asking', cls: 'badge-ok', note: 'Read-only, inside the allowed folders.' },
  ask: { label: 'asks first', cls: 'badge-accent', note: 'You approve each call, unless you switch on "always allow".' },
  never: { label: 'never', cls: 'badge-bad', note: 'Refused outright.' },
};

/**
 * Tools whose "always allow" is remembered per application or per action, never for the tool as
 * a whole. The API does not say which tools these are, so they are named here.
 */
const SCOPED: Record<string, string> = { launch_app: 'app', sauron__run_action: 'action' };

export function ToolsScreen() {
  const tools = useLoad<ToolsResponse>(() => api<ToolsResponse>('/tools'));
  const data = tools.data;

  const groups = useMemo(() => {
    if (!data) return [];
    const out: { title: string; note: string; tools: ToolInfo[] }[] = [];
    const builtin = data.tools.filter((t) => t.source === 'builtin');
    if (builtin.length) out.push({ title: 'Built in', note: 'Part of Saraswati', tools: builtin });
    const sauron = data.tools.filter((t) => t.source === 'sauron');
    if (sauron.length) out.push({ title: 'Sauron', note: 'The launcher bridge', tools: sauron });
    const sets = [...new Set(data.tools.filter((t) => t.source === 'mcp').map((t) => t.set))];
    for (const set of sets) {
      out.push({
        title: `MCP server: ${set.replace(/^mcp:/, '')}`,
        note: 'From mcp.json',
        tools: data.tools.filter((t) => t.source === 'mcp' && t.set === set),
      });
    }
    return out;
  }, [data]);

  const setAlways = async (tool: ToolInfo, allow: boolean) => {
    if (!data) return;
    // Show the change at once; put it back if the server refuses.
    const apply = (value: boolean) =>
      tools.set({ ...data, tools: data.tools.map((t) => (t.name === tool.name ? { ...t, always_allow: value } : t)) });
    apply(allow);
    try {
      await api('/policy/always-allow', { body: { tool: tool.name, allow } });
      forgetToolsCache();
      forgetToolSets();
    } catch (error) {
      apply(!allow);
      toast(`Could not change the rule for ${tool.name}. ${describeError(error)}`, 'bad');
    }
  };

  const removeAction = async (tool: ToolInfo, action: string) => {
    try {
      await api('/policy/always-allow', { body: { tool: `${tool.name}:${action}`, allow: false } });
      forgetToolsCache();
      await tools.reload();
    } catch (error) {
      toast(`Could not change the rule for ${action}. ${describeError(error)}`, 'bad');
    }
  };

  return (
    <div className="screen" data-testid="tools-screen">
      <div className="screen-inner">
        <header className="screen-head">
          <div>
            <h1 className="screen-title">Tools</h1>
            <p className="screen-lead">
              What a model may do on this computer, which folders it may touch, and a record of everything it asked
              for. A model cannot change anything on this screen.
            </p>
          </div>
        </header>

        {tools.error && <ErrorBanner message={`The tool list could not be loaded. ${tools.error}`} onRetry={() => void tools.reload()} />}

        <section className="section" aria-labelledby="tools-title">
          <div className="section-head">
            <h2 className="section-title" id="tools-title">
              Available tools
            </h2>
            {data && <span className="section-note">{plural(data.tools.length, 'tool')} in {plural(data.sets.length, 'set')}</span>}
          </div>
          {!data && !tools.error && (
            <div className="card card-pad">
              <SkeletonRows rows={6} />
            </div>
          )}
          {groups.map((group) => (
            <div key={group.title} className="card toolgroup" data-testid="tool-group">
              <div className="toolgroup-head">
                <strong>{group.title}</strong>
                <span className="muted">{group.note}</span>
              </div>
              <ul className="plain-list">
                {group.tools.map((tool) => {
                  const tier = TIER_TEXT[tool.tier] ?? TIER_TEXT['ask']!;
                  return (
                    <li key={tool.name} className="toolrow" data-testid="tool-row" data-tool={tool.name}>
                      <div className="toolrow-main">
                        <div className="row-wrap">
                          <strong className="mono">{tool.name}</strong>
                          <span className="badge">{tool.set}</span>
                          <span className={`badge ${tier.cls}`} title={tier.note} data-testid="tool-tier">
                            {tier.label}
                          </span>
                        </div>
                        <p className="soft">{tool.description}</p>
                        {(tool.always_allow_actions ?? []).length > 0 && (
                          <div className="row-wrap action-marks" data-testid="always-allow-actions">
                            <span className="hint">Always allowed for:</span>
                            {(tool.always_allow_actions ?? []).map((action) => (
                              <span key={action} className="chip chip-removable">
                                <span className="mono">{action}</span>
                                <button
                                  type="button"
                                  className="chip-remove"
                                  aria-label={`Stop always allowing ${action}`}
                                  title="Ask again for this action"
                                  onClick={() => void removeAction(tool, action)}
                                >
                                  <IconX small />
                                </button>
                              </span>
                            ))}
                          </div>
                        )}
                      </div>
                      {tool.tier === 'ask' && tool.always_allow_eligible === false && (
                        <span className="hint toolrow-switch" data-testid="always-allow-unavailable">
                          Asks every time
                        </span>
                      )}
                      {tool.tier === 'ask' && tool.always_allow_eligible !== false && SCOPED[tool.name] && (
                        <span className="hint toolrow-switch" data-testid="always-allow-scoped">
                          Allowed one {SCOPED[tool.name]} at a time, from its request
                        </span>
                      )}
                      {tool.tier === 'ask' && tool.always_allow_eligible !== false && !SCOPED[tool.name] && (
                        <label className="toolrow-switch">
                          <span className="hint">Always allow</span>
                          <Switch
                            checked={tool.always_allow}
                            onChange={(next) => void setAlways(tool, next)}
                            label={`Always allow ${tool.name}`}
                            testId="always-allow"
                          />
                        </label>
                      )}
                    </li>
                  );
                })}
              </ul>
            </div>
          ))}
        </section>

        <div className="grid-2">
          <section className="section" aria-labelledby="never-title">
            <div className="section-head">
              <h2 className="section-title" id="never-title">
                Never allowed
              </h2>
              <span className="section-note">Fixed rules</span>
            </div>
            <div className="card card-pad" data-testid="never-list">
              {!data ? (
                <SkeletonRows rows={5} />
              ) : (
                <>
                  <ul className="plain-list never">
                    {data.never.map((rule) => (
                      <li key={rule}>
                        <IconLock small />
                        <span>{rule}</span>
                      </li>
                    ))}
                  </ul>
                  <p className="hint" style={{ marginTop: '0.75rem' }}>
                    These are refused whatever a model says and cannot be approved, here or in chat.
                  </p>
                </>
              )}
            </div>
          </section>

          <section className="section" aria-labelledby="folders-title">
            <div className="section-head">
              <h2 className="section-title" id="folders-title">
                Folders and programs
              </h2>
            </div>
            {data ? (
              <FolderEditor
                policy={data.policy}
                onSaved={(policy) => {
                  tools.set({ ...data, policy });
                  forgetToolsCache();
                }}
              />
            ) : (
              <div className="card card-pad">
                <SkeletonRows rows={5} />
              </div>
            )}
          </section>
        </div>

        <McpSection initial={data?.mcp ?? null} onChanged={() => void tools.reload()} />
        <AuditSection />
      </div>
    </div>
  );
}

// --- folders --------------------------------------------------------------------------------------

function FolderEditor({ policy, onSaved }: { policy: Policy; onSaved: (policy: Policy) => void }) {
  const [read, setRead] = useState(policy.read_roots);
  const [write, setWrite] = useState(policy.write_roots);
  const [timeoutSecs, setTimeoutSecs] = useState(String(policy.approval_timeout_secs));
  // Older servers have no program list; the editor is shown only when the server sends one.
  const hasPrograms = Array.isArray(policy.allowed_programs);
  const [programs, setPrograms] = useState(policy.allowed_programs ?? []);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setRead(policy.read_roots);
    setWrite(policy.write_roots);
    setTimeoutSecs(String(policy.approval_timeout_secs));
    setPrograms(policy.allowed_programs ?? []);
  }, [policy]);

  const dirty =
    read.join('\n') !== policy.read_roots.join('\n') ||
    write.join('\n') !== policy.write_roots.join('\n') ||
    timeoutSecs !== String(policy.approval_timeout_secs) ||
    programs.join('\n') !== (policy.allowed_programs ?? []).join('\n');

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const body: Record<string, unknown> = { read_roots: read, write_roots: write };
      if (hasPrograms) body['allowed_programs'] = programs;
      const seconds = Number(timeoutSecs);
      if (Number.isFinite(seconds) && seconds > 0) body['approval_timeout_secs'] = Math.round(seconds);
      const result = await api<{ policy: Policy }>('/policy', { method: 'PUT', body });
      onSaved(result.policy);
      toast('Permissions saved.');
    } catch (e) {
      setError(describeError(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="card card-pad stack" data-testid="folder-editor">
      <PathList
        title="May read"
        hint="Tools can read, list and search inside these."
        paths={read}
        onChange={setRead}
        testId="read-roots"
      />
      <PathList
        title="May write"
        hint="Also readable. The first one is the workspace, where commands run."
        paths={write}
        onChange={setWrite}
        testId="write-roots"
      />
      {hasPrograms && (
        <PathList
          title="Programs run_command may start"
          hint="run_command starts one of these programs with plain arguments; there is no shell, so pipes and redirection do not work. Adding an interpreter such as python or node lets a script do anything you can do on this computer, so add one only if you would hand a model that much."
          paths={programs}
          onChange={setPrograms}
          testId="allowed-programs"
          placeholder="git"
          addLabel="Add a program run_command may start"
          empty="No programs: run_command cannot start anything."
          icon="program"
        />
      )}
      <div className="field" style={{ maxWidth: '16rem' }}>
        <label htmlFor="approval-timeout">Approval wait (seconds)</label>
        <input
          id="approval-timeout"
          className="input num"
          inputMode="numeric"
          value={timeoutSecs}
          onChange={(event) => setTimeoutSecs(event.target.value)}
        />
        <span className="hint">An unanswered request counts as "deny" after this long.</span>
      </div>
      {error && <ErrorBanner message={`The changes were not saved. ${error}`} />}
      <div className="row">
        <button type="button" className="btn btn-primary btn-sm" disabled={!dirty || saving} onClick={() => void save()} data-testid="save-folders">
          {saving && <span className="spinner" />}
          Save permissions
        </button>
        {dirty && (
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => {
              setRead(policy.read_roots);
              setWrite(policy.write_roots);
              setTimeoutSecs(String(policy.approval_timeout_secs));
              setPrograms(policy.allowed_programs ?? []);
              setError(null);
            }}
          >
            Discard changes
          </button>
        )}
      </div>
    </div>
  );
}

function PathList(props: {
  title: string;
  hint: string;
  paths: string[];
  onChange: (paths: string[]) => void;
  testId: string;
  placeholder?: string;
  addLabel?: string;
  empty?: string;
  icon?: 'folder' | 'program';
}) {
  const [draft, setDraft] = useState('');
  const add = () => {
    const value = draft.trim().replace(/^"|"$/g, '');
    if (!value) return;
    if (!props.paths.includes(value)) props.onChange([...props.paths, value]);
    setDraft('');
  };
  return (
    <div className="field" data-testid={props.testId}>
      <span className="label">{props.title}</span>
      <ul className="plain-list paths">
        {props.paths.length === 0 && <li className="muted">{props.empty ?? 'No folders.'}</li>}
        {props.paths.map((path) => (
          <li key={path}>
            {props.icon === 'program' ? <IconChevronRight small /> : <IconFolder small />}
            <span className="mono break grow">{path}</span>
            <button
              type="button"
              className="btn btn-sm btn-quiet btn-icon"
              aria-label={`Remove ${path}`}
              onClick={() => props.onChange(props.paths.filter((p) => p !== path))}
            >
              <IconX small />
            </button>
          </li>
        ))}
      </ul>
      <div className="row">
        <input
          className="input mono"
          value={draft}
          spellCheck={false}
          placeholder={props.placeholder ?? 'C:\\Users\\you\\Documents\\notes'}
          aria-label={props.addLabel ?? `Add a folder that tools ${props.title.toLowerCase()}`}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') {
              event.preventDefault();
              add();
            }
          }}
        />
        <button type="button" className="btn" onClick={add} disabled={!draft.trim()}>
          <IconPlus small />
          Add
        </button>
      </div>
      <span className="hint">{props.hint}</span>
    </div>
  );
}

// --- MCP ------------------------------------------------------------------------------------------

function McpSection({ initial, onChanged }: { initial: McpStatus[] | null; onChanged: () => void }) {
  const mcp = useLoad<{ path: string; servers: McpStatus[] }>(() => api('/mcp'));
  const [reloading, setReloading] = useState(false);
  const servers = mcp.data?.servers ?? initial;

  const reload = async () => {
    setReloading(true);
    try {
      const result = await api<{ servers: McpStatus[] }>('/mcp/reload', { body: {} });
      if (mcp.data) mcp.set({ ...mcp.data, servers: result.servers });
      const failed = result.servers.filter((s) => !s.connected).length;
      toast(failed ? `Reloaded. ${plural(failed, 'server')} did not connect.` : 'MCP servers reloaded.', failed ? 'bad' : 'info');
      forgetToolsCache();
      forgetToolSets();
      onChanged();
    } catch (error) {
      toast(`Could not reload the MCP servers. ${describeError(error)}`, 'bad');
    } finally {
      setReloading(false);
    }
  };

  return (
    <section className="section" aria-labelledby="mcp-title">
      <div className="section-head">
        <h2 className="section-title" id="mcp-title">
          MCP servers
        </h2>
        <button type="button" className="btn btn-sm" onClick={() => void reload()} disabled={reloading} data-testid="mcp-reload">
          {reloading ? <span className="spinner" /> : <IconRefresh small />}
          Reload
        </button>
      </div>
      {mcp.error && <ErrorBanner message={`The MCP configuration could not be read. ${mcp.error}`} onRetry={() => void mcp.reload()} />}
      <div className="card card-pad" data-testid="mcp-servers">
        {!servers && !mcp.error && <SkeletonRows rows={2} />}
        {servers && servers.length === 0 && (
          <div className="empty-card">
            <strong>No MCP servers are connected</strong>
            <span>
              Servers listed in the configuration file add their tools here. Edit the file, then press Reload.
            </span>
          </div>
        )}
        {servers && servers.length > 0 && (
          <ul className="plain-list">
            {servers.map((server) => (
              <li key={server.name} className="mcp-row" data-testid="mcp-server">
                <div className="row-wrap">
                  <IconPlug small className="muted" />
                  <strong className="mono">{server.name}</strong>
                  <span className={`badge ${server.connected ? 'badge-ok' : 'badge-bad'}`}>
                    {server.connected ? 'connected' : 'not connected'}
                  </span>
                  <span className="badge">{server.transport}</span>
                  {server.builtin && <span className="badge">ships with Saraswati</span>}
                  <span className="muted num">{plural(server.tools.length, 'tool')}</span>
                </div>
                {server.error && <p className="mcp-error break">{server.error}</p>}
                {server.tools.length > 0 && <p className="hint mono break">{server.tools.join(', ')}</p>}
              </li>
            ))}
          </ul>
        )}
        {mcp.data && (
          <p className="hint" style={{ marginTop: '0.75rem' }}>
            Configuration file: <span className="mono break">{mcp.data.path}</span>
          </p>
        )}
      </div>
    </section>
  );
}

// --- audit ----------------------------------------------------------------------------------------

const DECISION_CLASS: Record<string, string> = {
  allowed: 'badge-ok',
  denied: 'badge-bad',
  refused: 'badge-bad',
  timeout: 'badge-warn',
  invalid: 'badge-warn',
  unknown: 'badge-warn',
  repeated: 'badge-warn',
};

const DECIDED_BY: Record<string, string> = {
  user: 'you',
  policy: 'policy',
  'always-allow': 'always-allow rule',
  timeout: 'timeout',
  'cli-flag': 'command-line flag',
};

function AuditSection() {
  const [limit, setLimit] = useState(200);
  const audit = useLoad<AuditEntry[]>(async () => (await api<{ entries: AuditEntry[] }>(`/audit?limit=${limit}`)).entries);
  const titles = useLoad<Map<string, string>>(async () => {
    const { conversations } = await api<{ conversations: Conversation[] }>('/conversations');
    return new Map(conversations.map((c) => [c.id, c.title]));
  });
  const [filter, setFilter] = useState('');
  const [decision, setDecision] = useState('');

  const firstLoad = useRef(true);
  const reloadAudit = audit.reload;
  useEffect(() => {
    // The first load happens on mount; this runs again only when the page size grows.
    if (firstLoad.current) firstLoad.current = false;
    else void reloadAudit();
  }, [limit, reloadAudit]);

  const entries = audit.data;
  const shown = useMemo(() => {
    if (!entries) return [];
    const needle = filter.trim().toLowerCase();
    return entries.filter((e) => {
      if (decision && e.decision !== decision) return false;
      if (!needle) return true;
      const title = e.conversation_id ? (titles.data?.get(e.conversation_id) ?? '') : '';
      return [e.tool, compactJson(e.arguments), e.decision, e.decided_by, e.result_summary ?? '', title]
        .join(' ')
        .toLowerCase()
        .includes(needle);
    });
  }, [entries, filter, decision, titles.data]);

  const decisions = useMemo(() => [...new Set((entries ?? []).map((e) => e.decision))].sort(), [entries]);

  return (
    <section className="section" aria-labelledby="audit-title">
      <div className="section-head">
        <h2 className="section-title" id="audit-title">
          Audit log
        </h2>
        <span className="section-note">
          {entries ? `${shown.length} of ${entries.length} shown, newest first` : 'Every tool call a model asked for'}
        </span>
      </div>
      <div className="audit-bar">
        <div className="searchbox grow">
          <IconSearch small />
          <input
            type="search"
            className="input"
            placeholder="Filter by tool, argument, conversation or result"
            aria-label="Filter the audit log"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            data-testid="audit-filter"
          />
        </div>
        <select className="select audit-select" aria-label="Decision" value={decision} onChange={(event) => setDecision(event.target.value)}>
          <option value="">All decisions</option>
          {decisions.map((d) => (
            <option key={d} value={d}>
              {d}
            </option>
          ))}
        </select>
        <button type="button" className="btn" onClick={() => void audit.reload()} disabled={audit.loading}>
          {audit.loading ? <span className="spinner" /> : <IconRefresh small />}
          Refresh
        </button>
      </div>
      {audit.error && <ErrorBanner message={`The audit log could not be loaded. ${audit.error}`} onRetry={() => void audit.reload()} />}
      {!entries && !audit.error && (
        <div className="card card-pad">
          <SkeletonRows rows={5} />
        </div>
      )}
      {entries && entries.length === 0 && (
        <div className="card card-pad empty-card" data-testid="audit-empty">
          <strong>No tool calls yet</strong>
          <span>When a model asks to use a tool, the request and what was decided are written here.</span>
        </div>
      )}
      {entries && entries.length > 0 && shown.length === 0 && (
        <Banner kind="info">No entries match the filter.</Banner>
      )}
      {shown.length > 0 && (
        <div className="table-scroll audit-table" data-testid="audit-table">
          <table className="table">
            <thead>
              <tr>
                <th>Time</th>
                <th>Conversation</th>
                <th>Tool</th>
                <th>Arguments</th>
                <th>Decision</th>
                <th>Decided by</th>
                <th>Result</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((e) => {
                const args = compactJson(e.arguments);
                const title = e.conversation_id ? titles.data?.get(e.conversation_id) : null;
                return (
                  <tr key={e.id} data-testid="audit-row">
                    <td className="num nowrap">{dateTime(e.ts)}</td>
                    <td className="audit-conv">
                      {e.conversation_id ? (
                        title ? (
                          <button type="button" className="linklike truncate" title={title} onClick={() => navigate('chat', e.conversation_id)}>
                            {title}
                          </button>
                        ) : (
                          <span className="muted">deleted</span>
                        )
                      ) : (
                        <span className="muted">command line</span>
                      )}
                    </td>
                    <td className="mono nowrap">{e.tool}</td>
                    <td className="mono audit-args" title={args}>
                      {args}
                    </td>
                    <td>
                      <span className={`badge ${DECISION_CLASS[e.decision] ?? ''}`}>{e.decision}</span>
                    </td>
                    <td className="nowrap">{DECIDED_BY[e.decided_by] ?? e.decided_by}</td>
                    <td className="audit-result" title={e.result_summary ?? undefined}>
                      {e.result_summary ?? <span className="muted">none</span>}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
      {entries && entries.length >= limit && limit < 2000 && (
        <div>
          <button type="button" className="btn btn-sm" onClick={() => setLimit(Math.min(2000, limit * 5))}>
            Load older entries
          </button>
        </div>
      )}
    </section>
  );
}
