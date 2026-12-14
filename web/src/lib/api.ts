// The only place that talks to the backend. JSON in and out; streams are server-sent events
// read from a POST response body (EventSource cannot POST or send the bearer token).

const TOKEN_KEY = 'saraswati.token';

let token: string | null = null;
const authListeners = new Set<() => void>();

/** Reads the token from the URL fragment (then removes it from the address bar) or from storage. */
export function initToken(): void {
  const hash = window.location.hash;
  const match = /[#&]token=([^&]+)/.exec(hash);
  if (match?.[1]) {
    token = decodeURIComponent(match[1]);
    try {
      localStorage.setItem(TOKEN_KEY, token);
    } catch {
      // Storage can be unavailable (private mode); the token then lives for this page only.
    }
    const rest = hash.replace(/[#&]token=[^&]+/, '').replace(/^&/, '#');
    history.replaceState(null, '', window.location.pathname + window.location.search + (rest.length > 1 ? rest : ''));
  } else {
    try {
      token = localStorage.getItem(TOKEN_KEY);
    } catch {
      token = null;
    }
  }
}

export function getToken(): string | null {
  return token;
}

export function setToken(next: string | null): void {
  token = next && next.trim() ? next.trim() : null;
  try {
    if (token) localStorage.setItem(TOKEN_KEY, token);
    else localStorage.removeItem(TOKEN_KEY);
  } catch {
    // see initToken
  }
  authListeners.forEach((l) => l());
}

export function onAuthChange(listener: () => void): () => void {
  authListeners.add(listener);
  return () => authListeners.delete(listener);
}

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

/** Turns anything thrown into a sentence a person can act on. */
export function describeError(error: unknown): string {
  if (error instanceof ApiError) return error.message;
  if (error instanceof DOMException && error.name === 'AbortError') return 'Cancelled.';
  if (error instanceof TypeError) {
    return 'Saraswati is not answering. Check that `saraswati serve` is still running, then try again.';
  }
  if (error instanceof Error) return error.message;
  return String(error);
}

function headers(json: boolean): HeadersInit {
  const h: Record<string, string> = {};
  if (token) h['Authorization'] = `Bearer ${token}`;
  if (json) h['Content-Type'] = 'application/json';
  return h;
}

async function fail(response: Response): Promise<never> {
  let message = `The server answered ${response.status}.`;
  try {
    const body = (await response.json()) as { error?: string };
    if (body.error) message = body.error;
  } catch {
    // Not JSON: keep the generic message.
  }
  if (response.status === 401) {
    // A wrong or outdated token: forget it so the token screen comes back.
    setToken(null);
    message = 'The access token was not accepted. Paste the one `saraswati serve` printed.';
  }
  throw new ApiError(response.status, capitalize(message));
}

function capitalize(text: string): string {
  return text.length ? text.charAt(0).toUpperCase() + text.slice(1) : text;
}

interface RequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  body?: unknown;
  signal?: AbortSignal;
}

export async function api<T>(path: string, options: RequestOptions = {}): Promise<T> {
  const response = await fetch(`/api${path}`, {
    method: options.method ?? (options.body === undefined ? 'GET' : 'POST'),
    headers: headers(options.body !== undefined),
    body: options.body === undefined ? undefined : JSON.stringify(options.body),
    signal: options.signal,
    cache: 'no-store',
  });
  if (!response.ok) return fail(response);
  return (await response.json()) as T;
}

/**
 * POSTs `body` and calls `onEvent` for every `data:` line of the event stream. Resolves when the
 * stream ends; rejects on HTTP errors, network failures and aborts.
 */
export async function stream<E>(
  path: string,
  body: unknown,
  onEvent: (event: E) => void,
  signal?: AbortSignal,
): Promise<void> {
  const response = await fetch(`/api${path}`, {
    method: 'POST',
    headers: { ...headers(true), Accept: 'text/event-stream' },
    body: JSON.stringify(body),
    signal,
    cache: 'no-store',
  });
  if (!response.ok) return fail(response);
  if (!response.body) throw new ApiError(0, 'The server sent an empty reply.');
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';
  const flush = (block: string) => {
    const data: string[] = [];
    for (const line of block.split('\n')) {
      if (line.startsWith('data:')) data.push(line.slice(5).replace(/^ /, ''));
    }
    if (!data.length) return; // comments and keep-alives
    try {
      onEvent(JSON.parse(data.join('\n')) as E);
    } catch {
      // A line that is not JSON is ignored rather than ending the stream.
    }
  };
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    buffer += decoder.decode(value, { stream: true }).replace(/\r\n/g, '\n');
    let split = buffer.indexOf('\n\n');
    while (split !== -1) {
      flush(buffer.slice(0, split));
      buffer = buffer.slice(split + 2);
      split = buffer.indexOf('\n\n');
    }
  }
  if (buffer.trim()) flush(buffer);
}

export async function checkHealth(): Promise<{ ok: boolean; version: string } | null> {
  try {
    const response = await fetch('/api/health', { cache: 'no-store' });
    if (!response.ok) return null;
    return (await response.json()) as { ok: boolean; version: string };
  } catch {
    return null;
  }
}
