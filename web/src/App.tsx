import { useEffect, useState, type ReactNode } from 'react';
import { ChatScreen } from './chat/ChatScreen';
import { chatStore, refreshPending, waitingCount } from './chat/chatStore';
import { checkHealth, getToken, onAuthChange, setToken } from './lib/api';
import {
  appStore,
  findModel,
  liveStore,
  loadUi,
  navigate,
  refreshModels,
  requestFocus,
  useLayout,
  useLive,
  useRoute,
  type Screen,
} from './lib/app';
import { gbNumber } from './lib/format';
import { useStore } from './lib/store';
import { isActive, labStore, refreshLab } from './lab/lab';
import { GuideScreen } from './guide/GuideScreen';
import { LabScreen } from './lab/LabScreen';
import { StudioScreen } from './studio/StudioScreen';
import { isActive as studioActive, refreshStudio, studioStore } from './studio/studio';
import { MachineScreen } from './screens/MachineScreen';
import { ModelsScreen } from './screens/ModelsScreen';
import { SettingsScreen } from './screens/SettingsScreen';
import { ToolsScreen } from './screens/ToolsScreen';
import {
  IconChat,
  IconGuide,
  IconHelp,
  IconLab,
  IconMachine,
  IconModels,
  IconSettings,
  IconStudio,
  IconTools,
  LotusMark,
  Strings,
} from './ui/icons';
import { Banner, Dialog, ModelLabel, Toasts } from './ui/primitives';

const NAV: { screen: Screen; label: string; icon: ReactNode; key?: string; short?: string }[] = [
  { screen: 'chat', label: 'Chat', icon: <IconChat />, key: '1' },
  { screen: 'models', label: 'Models', icon: <IconModels />, key: '2' },
  { screen: 'machine', label: 'Machine', icon: <IconMachine />, key: '3' },
  { screen: 'tools', label: 'Tools', icon: <IconTools />, key: '4' },
  { screen: 'settings', label: 'Settings', icon: <IconSettings />, key: '5' },
  { screen: 'studio', label: 'Studio', icon: <IconStudio /> },
  { screen: 'lab', label: 'Lab', icon: <IconLab /> },
  { screen: 'guide', label: 'How it works', short: 'Guide', icon: <IconGuide /> },
];

function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT' || target.isContentEditable;
}

export function App() {
  const [token, setTokenState] = useState(getToken());
  useEffect(() => onAuthChange(() => setTokenState(getToken())), []);
  return (
    <>
      {token ? <Shell /> : <TokenGate />}
      <Toasts />
    </>
  );
}

// --- token screen ---------------------------------------------------------------------------------

function TokenGate() {
  const [value, setValue] = useState('');
  const [state, setState] = useState<'idle' | 'checking'>('idle');
  const [error, setError] = useState<string | null>(null);
  const [reachable, setReachable] = useState<boolean | null>(null);

  useEffect(() => {
    void checkHealth().then((health) => setReachable(health !== null));
  }, []);

  const submit = async () => {
    // Accept the bare token, or the whole address that `serve` printed.
    const pasted = value.trim();
    const candidate = /token=([^&\s]+)/.exec(pasted)?.[1] ?? pasted;
    if (!candidate) return;
    setState('checking');
    setError(null);
    try {
      const response = await fetch('/api/settings', { headers: { Authorization: `Bearer ${candidate}` }, cache: 'no-store' });
      if (response.status === 401) {
        setError('That token was not accepted. Copy it again from the line the server printed when it started.');
      } else if (!response.ok) {
        setError(`The server answered ${response.status}. Check that it is running, then try again.`);
      } else {
        setToken(candidate);
        return;
      }
    } catch {
      setError('The server is not answering. Start it with `saraswati serve`, then try again.');
    }
    setState('idle');
  };

  return (
    <div className="gate" data-testid="token-screen">
      <form
        className="gate-card"
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        <div className="brand">
          <LotusMark />
          <span className="brand-name">Saraswati</span>
        </div>
        <Strings />
        <h1 className="gate-title">Enter the access token</h1>
        <p className="soft" style={{ lineHeight: 1.6 }}>
          This page talks to the Saraswati server on this computer, and the server only answers requests that carry
          its token. Run <code>saraswati serve</code> and open the address it prints, or paste the part after{' '}
          <code>#token=</code> here.
        </p>
        {reachable === false && (
          <Banner kind="warn">
            The server is not answering at this address. Start it with <code>saraswati serve</code>.
          </Banner>
        )}
        <div className="field">
          <label htmlFor="token">Access token</label>
          <input
            id="token"
            className="input mono"
            autoFocus
            autoComplete="off"
            spellCheck={false}
            value={value}
            data-testid="token-input"
            placeholder="64 letters and digits"
            onChange={(event) => setValue(event.target.value)}
          />
        </div>
        {error && <Banner kind="bad">{error}</Banner>}
        <div className="row">
          <button type="submit" className="btn btn-primary" disabled={!value.trim() || state === 'checking'} data-testid="token-submit">
            {state === 'checking' && <span className="spinner" />}
            Continue
          </button>
          <span className="hint">The token is kept in this browser only.</span>
        </div>
        <p className="hint">
          On a phone: on the PC, open Settings, "Use from your phone", and scan the code or copy the link; the whole
          link can be pasted here.
        </p>
      </form>
    </div>
  );
}

// --- shell ----------------------------------------------------------------------------------------

function Shell() {
  const route = useRoute();
  const { layout, phone } = useLayout();
  const [help, setHelp] = useState(false);
  const waiting = useStore(chatStore, waitingCount);
  useLive(6000);

  useEffect(() => {
    void loadUi().catch(() => undefined);
    void refreshModels();
  }, []);

  // Approval requests can come from a turn started on another page or device.
  useEffect(() => {
    void refreshPending();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshPending();
    }, 4000);
    return () => window.clearInterval(timer);
  }, []);

  // A Lab job holds the GPU: the navigation says so on every screen.
  const labJob = useStore(labStore, (s) => s.status?.running_job ?? null);
  const labRunning = isActive(labJob);
  useEffect(() => {
    void refreshLab();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshLab();
    }, 10_000);
    return () => window.clearInterval(timer);
  }, []);

  // So is a picture or clip being made in the Studio.
  const studioJob = useStore(studioStore, (s) => s.status?.active ?? null);
  const studioRunning = studioActive(studioJob);
  useEffect(() => {
    void refreshStudio();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshStudio();
    }, 10_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    document.title = waiting > 0 ? `(${waiting}) Approval needed · Saraswati` : 'Saraswati';
  }, [waiting]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      // Ctrl is the documented modifier. Alt works too, because a browser tab keeps Ctrl+N and
      // Ctrl+1..5 for itself; in the desktop window both reach the page.
      const mod = (event.ctrlKey || event.metaKey || event.altKey) && !event.shiftKey;
      const key = event.key.toLowerCase();
      if (mod && key === 'n') {
        event.preventDefault();
        navigate('chat', null);
        requestFocus('composer');
        return;
      }
      if (mod && key === 'k') {
        event.preventDefault();
        navigate('chat');
        requestFocus('search');
        return;
      }
      if (mod && /^[1-5]$/.test(event.key)) {
        const target = NAV[Number(event.key) - 1];
        if (target) {
          event.preventDefault();
          navigate(target.screen);
          if (target.screen === 'chat') requestFocus('composer');
        }
        return;
      }
      // Ctrl+/ opens the shortcut list from anywhere, including while typing a message.
      if ((event.ctrlKey || event.metaKey) && event.key === '/') {
        event.preventDefault();
        setHelp(true);
        return;
      }
      if (isTyping(event.target)) return;
      if (event.key === '?' && !event.ctrlKey && !event.metaKey && !event.altKey) {
        event.preventDefault();
        setHelp(true);
      } else if (event.key === '/' && !event.ctrlKey && !event.metaKey && !event.altKey && route.screen === 'chat') {
        event.preventDefault();
        requestFocus('composer');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [route.screen]);

  return (
    <div className="shell">
      <nav className="nav" aria-label="Screens">
        <div className="brand">
          <LotusMark />
          <span className="brand-name">Saraswati</span>
        </div>
        {NAV.map((item) => (
          <a
            key={item.screen}
            className="nav-item"
            href={`#/${item.screen}`}
            aria-current={route.screen === item.screen ? 'page' : undefined}
            aria-label={item.label}
            title={item.key ? `${item.label} (Ctrl+${item.key})` : item.label}
            data-testid={`nav-${item.screen}`}
            onClick={(event) => {
              event.preventDefault();
              navigate(item.screen);
              if (item.screen === 'chat') requestFocus('composer');
            }}
          >
            {item.icon}
            <span>{phone ? (item.short ?? item.label) : item.label}</span>
            {item.screen === 'chat' && waiting > 0 ? (
              <span className="nav-badge" title="Tool calls waiting for approval">
                {waiting}
              </span>
            ) : item.screen === 'lab' ? (
              labRunning && (
                <span className="nav-badge nav-badge-dot" title="A Lab job is running" data-testid="nav-lab-running">
                  <span className="sr-only">A job is running</span>
                </span>
              )
            ) : item.screen === 'studio' ? (
              studioRunning && (
                <span className="nav-badge nav-badge-dot" title="The Studio is making something" data-testid="nav-studio-running">
                  <span className="sr-only">Something is being made</span>
                </span>
              )
            ) : (
              item.key && <kbd>Ctrl {item.key}</kbd>
            )}
          </a>
        ))}
        <div className="nav-spacer" />
        {labJob && labRunning && (
          <button
            type="button"
            className="nav-lab"
            onClick={() => navigate('lab', labJob.id)}
            title="Open the running Lab job"
            data-testid="lab-indicator"
          >
            <span className="spinner" />
            <span>Lab job running</span>
          </button>
        )}
        <NavStatus />
        <button type="button" className="nav-item nav-extra" onClick={() => setHelp(true)} aria-label="Keyboard shortcuts" title="Keyboard shortcuts (Ctrl+/)" data-testid="open-help">
          <IconHelp />
          <span>Shortcuts</span>
          <kbd>?</kbd>
        </button>
      </nav>

      <main className="main">
        {route.screen === 'chat' && <ChatScreen id={route.id} layout={layout} phone={phone} />}
        {route.screen === 'models' && <ModelsScreen />}
        {route.screen === 'machine' && <MachineScreen />}
        {route.screen === 'tools' && <ToolsScreen />}
        {route.screen === 'settings' && <SettingsScreen />}
        {route.screen === 'studio' && <StudioScreen id={route.id} />}
        {route.screen === 'lab' && <LabScreen jobId={route.id} />}
        {route.screen === 'guide' && <GuideScreen />}
      </main>

      {help && <ShortcutHelp onClose={() => setHelp(false)} />}
    </div>
  );
}

/** A small always-visible reading of GPU memory and what is loaded. Opens the Machine screen. */
function NavStatus() {
  const live = useStore(liveStore, (s) => s.live);
  const error = useStore(liveStore, (s) => s.error);
  const defaultModel = useStore(appStore, (s) => s.models?.default_model ?? null);
  const models = useStore(appStore, (s) => s.models);
  const labelled = (live?.loaded ?? []).map((m) => findModel(models, m.name)?.label).find(Boolean);
  const gpu = live?.gpus.find((g) => g.vram_total_bytes != null);
  const used = gpu?.vram_used_bytes ?? null;
  const total = gpu?.vram_total_bytes ?? null;
  const share = used != null && total ? (used / total) * 100 : null;
  const loaded = live?.loaded ?? [];
  return (
    <button type="button" className="nav-status" onClick={() => navigate('machine')} title="Open the Machine screen" data-testid="nav-status">
      <span className="nav-status-row">
        <span className="eyebrow nowrap">GPU</span>
        <span className="num nowrap">{used != null && total != null ? `${(used / 1e9).toFixed(1)} / ${gbNumber(total / 1e9)}` : live || error ? 'no reading' : '...'}</span>
      </span>
      <span className="meter" aria-hidden="true">
        <span className={share != null && share > 92 ? 'bad' : share != null && share > 80 ? 'warn' : 'accent'} style={{ width: `${share ?? 0}%` }} />
      </span>
      <span className="nav-status-row">
        <span className="row" style={{ gap: '0.4375rem' }}>
          <span className={`dot ${loaded.length ? 'dot-ok' : ''}`} />
          <span className="truncate" style={{ maxWidth: '9rem' }}>
            {loaded.length ? loaded.map((m) => m.name).join(', ') : live ? 'Nothing loaded' : (defaultModel ?? 'Connecting')}
          </span>
        </span>
        <ModelLabel label={labelled} />
      </span>
    </button>
  );
}

function ShortcutHelp({ onClose }: { onClose: () => void }) {
  const rows: [string, string[][]][] = [
    ['New chat', [['Ctrl', 'N'], ['Alt', 'N']]],
    ['Search conversations', [['Ctrl', 'K']]],
    ['Switch screen: Chat, Models, Machine, Tools, Settings', [['Ctrl', '1..5'], ['Alt', '1..5']]],
    ['Send the message', [['Enter']]],
    ['New line in the message', [['Shift', 'Enter']]],
    ['Stop the reply', [['Esc']]],
    ['Jump to the message box', [['/']]],
    ['Rename or delete the selected conversation', [['F2'], ['Del']]],
    ['Close a menu or dialog', [['Esc']]],
    ['Show this list', [['?'], ['Ctrl', '/']]],
  ];
  return (
    <Dialog
      title="Keyboard shortcuts"
      onClose={onClose}
      testId="shortcut-help"
      actions={
        <button type="button" className="btn" onClick={onClose} data-autofocus>
          Close
        </button>
      }
    >
      <dl className="shortcuts">
        {rows.map(([label, combos]) => (
          <div key={label} style={{ display: 'contents' }}>
            <dt>{label}</dt>
            <dd>
              {combos.map((combo, index) => (
                <span key={index} className="row" style={{ gap: '0.1875rem' }}>
                  {index > 0 && <span style={{ margin: '0 0.25rem' }}>or</span>}
                  {combo.map((key) => (
                    <kbd key={key}>{key}</kbd>
                  ))}
                </span>
              ))}
            </dd>
          </div>
        ))}
      </dl>
      <p className="hint" style={{ marginTop: '1rem' }}>
        The single keys (? and /) work when you are not typing in a box. In a browser tab, Ctrl+N and Ctrl+1..5 belong
        to the browser, so use the Alt versions there; in the Saraswati window both work.
      </p>
    </Dialog>
  );
}
