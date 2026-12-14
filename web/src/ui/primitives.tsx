import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
  type RefObject,
} from 'react';
import { createPortal } from 'react-dom';
import { describeError } from '../lib/api';
import { createStore, useStore } from '../lib/store';
import type { FitReport } from '../lib/types';
import { IconAlert, IconCheck, IconCopy, IconInfo, IconX } from './icons';

// --- fit badge and model label --------------------------------------------------------------------

const FIT_CLASS: Record<string, string> = { gpu: 'badge-ok', ram_offload: 'badge-warn', wont_fit: 'badge-bad' };

/** The fit verdict, with a shape as well as a colour so it does not rely on colour alone. */
export function FitBadge({ fit, title }: { fit: FitReport; title?: boolean }) {
  return (
    <span
      className={`badge ${FIT_CLASS[fit.fit] ?? ''}`}
      data-testid="fit-badge"
      data-fit={fit.fit}
      title={title === false ? undefined : fit.explanation}
    >
      <svg viewBox="0 0 10 10" aria-hidden="true">
        {fit.fit === 'gpu' && <circle cx="5" cy="5" r="4" fill="currentColor" />}
        {fit.fit === 'ram_offload' && (
          <>
            <circle cx="5" cy="5" r="3.500" fill="none" stroke="currentColor" strokeWidth="1.400" />
            <path d="M5 1.500a3.500 3.500 0 0 0 0 7Z" fill="currentColor" />
          </>
        )}
        {fit.fit === 'wont_fit' && (
          <path d="m2 2 6 6M8 2 2 8" stroke="currentColor" strokeWidth="1.600" strokeLinecap="round" fill="none" />
        )}
      </svg>
      {fit.label}
    </span>
  );
}

/** `modified` / `fine-tuned`: shown wherever the model's name is. */
export function ModelLabel({ label }: { label: string | null | undefined }) {
  if (!label) return null;
  return (
    <span className="badge badge-accent" data-testid="model-label">
      {label}
    </span>
  );
}

// --- switch ---------------------------------------------------------------------------------------

export function Switch(props: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  disabled?: boolean;
  testId?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      className="switch"
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      data-testid={props.testId}
      onClick={() => props.onChange(!props.checked)}
    />
  );
}

// --- copy -----------------------------------------------------------------------------------------

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // Clipboard access can be refused (for example over plain http on a Tailscale address).
    const area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    let ok = false;
    try {
      ok = document.execCommand('copy');
    } catch {
      ok = false;
    }
    area.remove();
    return ok;
  }
}

export function CopyButton({
  text,
  label = 'Copy',
  quiet = true,
  testId,
}: {
  text: string;
  label?: string;
  quiet?: boolean;
  testId?: string;
}) {
  const [copied, setCopied] = useState(false);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return (
    <button
      type="button"
      className={`btn btn-sm ${quiet ? 'btn-quiet' : ''}`}
      data-testid={testId}
      onClick={async () => {
        if (await copyText(text)) {
          setCopied(true);
          window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => setCopied(false), 1500);
        } else {
          toast('Copying was blocked by the browser. Select the text and copy it by hand.', 'bad');
        }
      }}
    >
      {copied ? <IconCheck small /> : <IconCopy small />}
      {copied ? 'Copied' : label}
    </button>
  );
}

// --- banners --------------------------------------------------------------------------------------

export function Banner(props: {
  kind?: 'bad' | 'warn' | 'info';
  children: ReactNode;
  actions?: ReactNode;
  testId?: string;
}) {
  const kind = props.kind ?? 'info';
  return (
    <div className={`banner banner-${kind}`} role={kind === 'bad' ? 'alert' : 'status'} data-testid={props.testId}>
      {kind === 'info' ? <IconInfo /> : <IconAlert />}
      <div className="grow break">{props.children}</div>
      {props.actions && <div className="banner-actions">{props.actions}</div>}
    </div>
  );
}

export function ErrorBanner({ message, onRetry }: { message: string; onRetry?: () => void }) {
  return (
    <Banner
      kind="bad"
      actions={
        onRetry && (
          <button type="button" className="btn btn-sm" onClick={onRetry}>
            Try again
          </button>
        )
      }
    >
      {message}
    </Banner>
  );
}

export function Skeleton({ width, height }: { width?: string; height?: string }) {
  return <span className="skeleton" style={{ width: width ?? '100%', height }} aria-hidden="true" />;
}

export function SkeletonRows({ rows = 4 }: { rows?: number }) {
  const widths = ['72%', '94%', '58%', '86%', '66%', '90%'];
  return (
    <div className="stack" aria-busy="true" aria-label="Loading">
      {Array.from({ length: rows }, (_, i) => (
        <Skeleton key={i} width={widths[i % widths.length]} />
      ))}
    </div>
  );
}

// --- popover --------------------------------------------------------------------------------------

const FOCUSABLE =
  'button:not(:disabled), [href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

export function Popover(props: {
  open: boolean;
  anchor: RefObject<HTMLElement | null>;
  onClose: () => void;
  children: ReactNode;
  align?: 'start' | 'end';
  label: string;
  width?: string;
  testId?: string;
}) {
  const { open, anchor, onClose } = props;
  const ref = useRef<HTMLDivElement>(null);
  const [style, setStyle] = useState<CSSProperties>({ visibility: 'hidden' });
  const autoFocused = useRef<HTMLElement | null>(null);

  const place = useCallback(() => {
    const target = anchor.current;
    const pop = ref.current;
    if (!target || !pop) return;
    const a = target.getBoundingClientRect();
    const p = pop.getBoundingClientRect();
    const gap = 6;
    const margin = 8;
    let left = props.align === 'end' ? a.right - p.width : a.left;
    left = Math.max(margin, Math.min(left, window.innerWidth - p.width - margin));
    const below = window.innerHeight - a.bottom - gap - margin;
    const above = a.top - gap - margin;
    let top: number;
    let maxHeight: number;
    if (p.height <= below || below >= above) {
      top = a.bottom + gap;
      maxHeight = below;
    } else {
      maxHeight = above;
      top = Math.max(margin, a.top - gap - Math.min(p.height, above));
    }
    setStyle({ left, top, maxHeight, visibility: 'visible' });
  }, [anchor, props.align]);

  useLayoutEffect(() => {
    if (!open) return;
    place();
    const pop = ref.current;
    // Content that loads later changes the size: place again, and if the reader has not moved
    // the focus since the menu opened, give it to the item that is now marked as the one to start on.
    const observer = new ResizeObserver(() => {
      place();
      const preferred = pop?.querySelector<HTMLElement>('[data-autofocus]');
      if (preferred && document.activeElement === autoFocused.current && preferred !== autoFocused.current) {
        preferred.focus({ preventScroll: true });
        autoFocused.current = preferred;
      }
    });
    if (pop) observer.observe(pop);
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, true);
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', place, true);
    };
  }, [open, place]);

  // Focus moves into the menu once it has been placed (a hidden element cannot take focus).
  const placed = style.visibility === 'visible';
  useLayoutEffect(() => {
    if (!open || !placed) return;
    const pop = ref.current;
    const first = pop?.querySelector<HTMLElement>('[data-autofocus]') ?? pop?.querySelector<HTMLElement>(FOCUSABLE);
    first?.focus({ preventScroll: true });
    autoFocused.current = first ?? null;
  }, [open, placed]);

  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (ref.current?.contains(target) || anchor.current?.contains(target)) return;
      onClose();
    };
    // Esc closes the menu wherever the focus is, and is used up here so that it does not also
    // stop a reply that is being generated.
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
      anchor.current?.focus();
    };
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('keydown', escape, true);
    return () => {
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('keydown', escape, true);
    };
  }, [open, anchor, onClose]);

  if (!open) return null;

  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp' || event.key === 'Home' || event.key === 'End') {
      const target = event.target as HTMLElement;
      if (target.tagName === 'TEXTAREA' || (target.tagName === 'INPUT' && event.key !== 'ArrowDown' && event.key !== 'ArrowUp')) {
        return;
      }
      const items = Array.from(ref.current?.querySelectorAll<HTMLElement>('.menu-item:not(:disabled)') ?? []);
      if (!items.length) return;
      event.preventDefault();
      const index = items.indexOf(document.activeElement as HTMLElement);
      let next = 0;
      if (event.key === 'ArrowDown') next = index === -1 ? 0 : (index + 1) % items.length;
      else if (event.key === 'ArrowUp') next = index <= 0 ? items.length - 1 : index - 1;
      else if (event.key === 'End') next = items.length - 1;
      items[next]?.focus();
    }
  };

  return createPortal(
    <div
      ref={ref}
      className="popover"
      role="dialog"
      aria-label={props.label}
      style={{ ...style, width: props.width }}
      onKeyDown={onKeyDown}
      data-testid={props.testId}
    >
      {props.children}
    </div>,
    document.body,
  );
}

// --- dialog ---------------------------------------------------------------------------------------

export function Dialog(props: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  actions?: ReactNode;
  wide?: boolean;
  /** Rise from the bottom edge, full width: the natural place for a thumb on a phone. */
  sheet?: boolean;
  testId?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const previous = useRef<Element | null>(null);

  useEffect(() => {
    previous.current = document.activeElement;
    const box = ref.current;
    const first = box?.querySelector<HTMLElement>('[data-autofocus]') ?? box?.querySelector<HTMLElement>(FOCUSABLE);
    (first ?? box)?.focus();
    return () => {
      if (previous.current instanceof HTMLElement) previous.current.focus();
    };
  }, []);

  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      props.onClose();
      return;
    }
    if (event.key === 'Tab') {
      const items = Array.from(ref.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? []);
      if (!items.length) return;
      const first = items[0]!;
      const last = items[items.length - 1]!;
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }
  };

  return createPortal(
    <div
      className={`scrim${props.sheet ? ' scrim-sheet' : ''}`}
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) props.onClose();
      }}
    >
      <div
        ref={ref}
        className={`dialog${props.sheet ? ' dialog-sheet' : ''}`}
        role="dialog"
        aria-modal="true"
        aria-label={props.title}
        tabIndex={-1}
        style={props.wide ? { width: 'min(44rem, 100%)' } : undefined}
        onKeyDown={onKeyDown}
        data-testid={props.testId}
      >
        <h2>{props.title}</h2>
        {props.children}
        {props.actions && <div className="dialog-actions">{props.actions}</div>}
      </div>
    </div>,
    document.body,
  );
}

export function ConfirmDialog(props: {
  title: string;
  children: ReactNode;
  confirm: string;
  danger?: boolean;
  onConfirm: () => Promise<void> | void;
  onClose: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <Dialog
      title={props.title}
      onClose={props.onClose}
      actions={
        <>
          <button type="button" className="btn" onClick={props.onClose} data-autofocus>
            Cancel
          </button>
          <button
            type="button"
            className={`btn ${props.danger ? 'btn-danger' : 'btn-primary'}`}
            disabled={busy}
            data-testid="confirm"
            onClick={async () => {
              setBusy(true);
              setError(null);
              try {
                await props.onConfirm();
                props.onClose();
              } catch (e) {
                setError(describeError(e));
                setBusy(false);
              }
            }}
          >
            {busy && <span className="spinner" />}
            {props.confirm}
          </button>
        </>
      }
    >
      <div className="stack soft">
        {props.children}
        {error && <ErrorBanner message={error} />}
      </div>
    </Dialog>
  );
}

// --- toasts ---------------------------------------------------------------------------------------

interface Toast {
  id: number;
  message: string;
  kind: 'info' | 'bad';
}

const toastStore = createStore<Toast[]>([]);
let toastId = 0;

export function toast(message: string, kind: 'info' | 'bad' = 'info'): void {
  const id = ++toastId;
  toastStore.set((list) => [...list.slice(-3), { id, message, kind }]);
  window.setTimeout(() => dismissToast(id), kind === 'bad' ? 9000 : 4000);
}

function dismissToast(id: number): void {
  toastStore.set((list) => list.filter((t) => t.id !== id));
}

export function Toasts() {
  const list = useStore(toastStore, (s) => s);
  if (!list.length) return null;
  return (
    <div className="toasts" aria-live="polite">
      {list.map((t) => (
        <div key={t.id} className={`toast ${t.kind === 'bad' ? 'toast-bad' : ''}`} role={t.kind === 'bad' ? 'alert' : 'status'}>
          <div className="grow break">{t.message}</div>
          <button type="button" className="btn btn-sm btn-quiet btn-icon" aria-label="Dismiss" onClick={() => dismissToast(t.id)}>
            <IconX small />
          </button>
        </div>
      ))}
    </div>
  );
}

// --- sparkline ------------------------------------------------------------------------------------

/** A small history line. `max` fixes the scale (for percentages); otherwise it fits the data. */
export function Sparkline({ values, max, label }: { values: number[]; max?: number; label: string }) {
  const width = 120;
  const height = 32;
  const top = Math.max(max ?? 0, ...values, 1e-9);
  const count = Math.max(values.length, 2);
  const points = values.map((value, index) => {
    const x = (index / (count - 1)) * width;
    const y = height - 2 - (Math.min(value, top) / top) * (height - 4);
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });
  const line = points.join(' ');
  const lastX = values.length ? ((values.length - 1) / (count - 1)) * width : 0;
  return (
    <svg className="sparkline" viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" role="img" aria-label={label}>
      {values.length > 1 && (
        <>
          <polygon points={`0,${height} ${line} ${lastX.toFixed(1)},${height}`} className="sparkline-area" />
          <polyline points={line} className="sparkline-line" />
        </>
      )}
    </svg>
  );
}

// --- data loading ---------------------------------------------------------------------------------

export interface Loaded<T> {
  data: T | null;
  error: string | null;
  loading: boolean;
  reload: () => Promise<void>;
  set: (value: T) => void;
}

/** Loads once on mount; `reload` fetches again and keeps the old data on screen meanwhile. */
export function useLoad<T>(load: () => Promise<T>): Loaded<T> {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const loader = useRef(load);
  loader.current = load;
  const alive = useRef(true);
  const reload = useCallback(async () => {
    setLoading(true);
    try {
      const value = await loader.current();
      if (!alive.current) return;
      setData(value);
      setError(null);
    } catch (e) {
      if (alive.current) setError(describeError(e));
    } finally {
      if (alive.current) setLoading(false);
    }
  }, []);
  useEffect(() => {
    alive.current = true;
    void reload();
    return () => {
      alive.current = false;
    };
  }, [reload]);
  return { data, error, loading, reload, set: setData };
}
