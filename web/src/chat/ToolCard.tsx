import { useEffect, useState } from 'react';
import { prettyJson } from '../lib/format';
import { IconAlert, IconCheck, IconChevronRight, IconLock, IconShield, IconTools, IconX } from '../ui/icons';
import { useStore } from '../lib/store';
import { answerApproval, chatStore, type ToolView } from './chatStore';

const DENIED_TITLE: Record<string, string> = {
  denied: 'Denied',
  refused: 'Refused by policy',
  timeout: 'Timed out',
  invalid: 'Invalid arguments',
  unknown: 'Unknown tool',
  repeated: 'Repeated call',
  cancelled: 'Cancelled',
  interrupted: 'Interrupted',
};

const DECIDED_BY: Record<string, string> = {
  user: 'you',
  policy: 'the permission policy',
  'always-allow': 'your "always allow" rule',
  timeout: 'the approval timeout',
  'cli-flag': 'a command-line flag',
};

function sentence(text: string): string {
  const trimmed = text.trim();
  if (!trimmed) return trimmed;
  const capital = trimmed.charAt(0).toUpperCase() + trimmed.slice(1);
  return /[.!?]$/.test(capital) ? capital : `${capital}.`;
}

/** Seconds left before an unanswered request counts as "deny", ticking once a second. */
function useSecondsLeft(expiresAt: number | undefined, active: boolean): number | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active || expiresAt == null) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [active, expiresAt]);
  if (!active || expiresAt == null) return null;
  return Math.max(0, Math.ceil((expiresAt - now) / 1000));
}

function clockLeft(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

function stateLabel(tool: ToolView): string {
  switch (tool.state) {
    case 'waiting':
      return 'Waiting for approval';
    case 'requested':
      return 'Starting';
    case 'running':
      return 'Running';
    case 'done':
      return tool.ok === false ? 'Failed' : 'Done';
    case 'denied':
      return DENIED_TITLE[tool.decision ?? 'denied'] ?? 'Denied';
  }
}

/** One tool call: what was asked for, who decided, and what came back. */
export function ToolCard({ tool, conversationId }: { tool: ToolView; conversationId: string }) {
  const [open, setOpen] = useState(false);
  // Some tools must ask every time; the server says which.
  const canAlways = useStore(chatStore, (s) => s.toolInfo[tool.name]?.always_allow_eligible !== false);
  const waiting = tool.state === 'waiting';
  const failed = tool.state === 'done' && tool.ok === false;
  const tone = waiting ? 'waiting' : tool.state === 'denied' ? 'denied' : failed ? 'failed' : tool.state === 'done' ? 'done' : 'active';
  const hasArguments = tool.arguments !== undefined;
  const showBody = waiting || open;
  const result = (tool.content ?? '').trimEnd();
  const secondsLeft = useSecondsLeft(tool.expiresAt, waiting);
  // For a Sauron action the server keeps "always" to that one action, and for launch_app to that
  // one application (and address, when there is one), not to the whole tool.
  const alwaysLabel =
    tool.name === 'sauron__run_action'
      ? 'Always allow this action'
      : tool.name === 'launch_app'
        ? 'Always allow this app'
        : `Always allow ${tool.name}`;
  const launch = tool.name === 'launch_app' ? launchDetails(tool.arguments) : null;

  const answer = (allow: boolean, always: boolean) => void answerApproval(conversationId, tool.id, allow, always);

  return (
    <div
      className={`toolcard toolcard-${tone}`}
      data-testid="tool-card"
      data-state={tool.state}
      data-tool={tool.name}
      data-decision={tool.decision}
    >
      <button
        type="button"
        className="toolcard-head"
        aria-expanded={showBody}
        disabled={waiting}
        onClick={() => setOpen((v) => !v)}
      >
        <span className="toolcard-icon">
          {tool.state === 'running' || tool.state === 'requested' ? (
            <span className="spinner" />
          ) : waiting ? (
            <IconShield small />
          ) : tool.state === 'denied' ? (
            <IconX small />
          ) : failed ? (
            <IconAlert small />
          ) : (
            <IconCheck small />
          )}
        </span>
        <span className="toolcard-name mono">{tool.name}</span>
        <span className="toolcard-state" data-testid="tool-state">
          {stateLabel(tool)}
        </span>
        <span className="toolcard-summary truncate">
          {tool.state === 'done' && tool.summary
            ? tool.summary
            : tool.state === 'denied' && tool.denyReason
              ? sentence(tool.denyReason)
              : summarizeArguments(tool.arguments)}
        </span>
        {!waiting && <IconChevronRight small className={`toolcard-chevron${open ? ' open' : ''}`} />}
      </button>

      {showBody && (
        <div className="toolcard-body">
          {waiting && (
            <p className="toolcard-ask">
              The model wants to run <strong className="mono">{tool.name}</strong> with these arguments. Nothing
              happens until you answer.
            </p>
          )}
          {launch && (
            <div className="toolcard-launch" data-testid="tool-launch">
              <span className="toolcard-launch-app" data-testid="tool-launch-app">
                {launch.app}
              </span>
              {launch.url && (
                <span className="toolcard-launch-target break" data-testid="tool-launch-target">
                  <span className="muted">Address</span> <span className="mono">{launch.url}</span>
                </span>
              )}
              {launch.file && (
                <span className="toolcard-launch-target break" data-testid="tool-launch-target">
                  <span className="muted">File</span> <span className="mono">{launch.file}</span>
                </span>
              )}
              {!launch.url && !launch.file && <span className="muted">Opens the application with nothing else.</span>}
            </div>
          )}
          <div className="toolcard-section">
            <div className="toolcard-label">
              <IconTools small /> {launch ? 'Exact arguments' : 'Arguments'}
            </div>
            {hasArguments ? (
              <pre className="toolcard-pre" data-testid="tool-arguments">
                {prettyJson(tool.arguments)}
              </pre>
            ) : (
              <p className="hint">The arguments were not recorded for this call.</p>
            )}
          </div>

          {tool.reason && tool.state !== 'denied' && (
            <p className="hint">
              <IconLock small className="inline-icon" /> Tier <strong>{String(tool.tier ?? 'ask')}</strong>:{' '}
              {tool.reason}
              {tool.decidedBy && tool.state !== 'waiting' ? `. Allowed by ${DECIDED_BY[tool.decidedBy] ?? tool.decidedBy}.` : '.'}
            </p>
          )}

          {tool.state === 'denied' && (
            <div className="toolcard-section">
              <div className="toolcard-label">
                <IconX small /> {DENIED_TITLE[tool.decision ?? 'denied'] ?? 'Denied'}
                {tool.decidedBy ? ` by ${DECIDED_BY[tool.decidedBy] ?? tool.decidedBy}` : ''}
              </div>
              <p className="toolcard-reason" data-testid="tool-reason">
                {sentence(tool.denyReason ?? 'This call did not run.')}
                {tool.decision === 'refused' ? ' This kind of call cannot be approved.' : ''}
              </p>
            </div>
          )}

          {tool.state === 'done' && (
            <div className="toolcard-section">
              <div className="toolcard-label">
                {failed ? <IconAlert small /> : <IconCheck small />} Result
              </div>
              {result ? (
                <pre className="toolcard-pre toolcard-result" data-testid="tool-result">
                  {result}
                </pre>
              ) : (
                <p className="hint">The tool returned nothing.</p>
              )}
            </div>
          )}

          {waiting && (
            <>
              <div className="toolcard-actions">
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={tool.answering}
                  onClick={() => answer(true, false)}
                  data-testid="tool-allow"
                >
                  Allow
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={tool.answering}
                  onClick={() => answer(false, false)}
                  data-testid="tool-deny"
                >
                  Deny
                </button>
                {canAlways ? (
                  <button
                    type="button"
                    className="btn btn-quiet"
                    disabled={tool.answering}
                    onClick={() => answer(true, true)}
                    data-testid="tool-always"
                    title={`Allow now, and stop asking: ${alwaysLabel.toLowerCase()}`}
                  >
                    {alwaysLabel}
                  </button>
                ) : (
                  <span className="hint" data-testid="tool-always-unavailable">
                    {tool.name} asks every time.
                  </span>
                )}
                {tool.answering && <span className="spinner" />}
                {secondsLeft != null && !tool.answering && (
                  <span className="toolcard-countdown num" data-testid="tool-countdown" title="An unanswered request counts as deny">
                    {secondsLeft > 0 ? `Denied if unanswered in ${clockLeft(secondsLeft)}` : 'Timing out'}
                  </span>
                )}
              </div>
              {tool.answerError && (
                <p className="toolcard-reason" role="alert">
                  {tool.answerError}
                </p>
              )}
            </>
          )}
        </div>
      )}
    </div>
  );
}

/** What a launch_app call would open, pulled out of its arguments for reading at a glance. */
function launchDetails(value: unknown): { app: string; url: string | null; file: string | null } | null {
  if (!value || typeof value !== 'object') return null;
  const args = value as Record<string, unknown>;
  if (typeof args['app'] !== 'string' || !args['app'].trim()) return null;
  const text = (key: string) => (typeof args[key] === 'string' && (args[key] as string).trim() ? (args[key] as string) : null);
  return { app: args['app'], url: text('url'), file: text('file') };
}

function summarizeArguments(value: unknown): string {
  if (value === undefined || value === null) return '';
  if (typeof value !== 'object') return String(value);
  const parts: string[] = [];
  for (const [key, item] of Object.entries(value as Record<string, unknown>)) {
    const text = typeof item === 'string' ? item : JSON.stringify(item);
    parts.push(`${key}: ${text.length > 80 ? `${text.slice(0, 77)}...` : text}`);
  }
  return parts.join('  ·  ');
}
