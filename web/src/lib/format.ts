// Number, size and time formatting. Sizes are decimal GB throughout, to match the fit reports
// the backend writes ("10.9 GB needed, 12.5 GB usable").

export function gb(bytes: number | null | undefined, digits = 1): string {
  if (bytes == null) return 'unknown';
  const value = bytes / 1e9;
  if (value < 0.1) return `${Math.round(bytes / 1e6)} MB`;
  return `${value.toFixed(value >= 100 ? 0 : digits)} GB`;
}

export function gbNumber(value: number | null | undefined, digits = 1): string {
  if (value == null) return 'unknown';
  return `${value.toFixed(digits)} GB`;
}

export function tokens(count: number | null | undefined): string {
  if (count == null) return 'unknown';
  if (count >= 1024 && count % 1024 === 0) return `${count / 1024}k`;
  return count.toLocaleString('en-US');
}

export function ms(value: number | null | undefined): string {
  if (value == null) return 'unknown';
  if (value < 1000) return `${Math.round(value)} ms`;
  return `${(value / 1000).toFixed(value < 10_000 ? 2 : 1)} s`;
}

export function rate(value: number | null | undefined): string {
  if (value == null) return 'unknown';
  return value >= 100 ? value.toFixed(0) : value.toFixed(1);
}

export function percent(value: number | null | undefined): string {
  if (value == null) return 'unknown';
  return `${Math.round(value)}%`;
}

/** Store timestamps are milliseconds; probe timestamps are seconds. */
function toDate(ts: number): Date {
  return new Date(ts < 1e11 ? ts * 1000 : ts);
}

export function clock(ts: number): string {
  return toDate(ts).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}

export function dateTime(ts: number): string {
  const d = toDate(ts);
  const day = d.toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
  return `${day}, ${clock(ts)}`;
}

export function relativeDay(ts: number, now = Date.now()): string {
  const d = toDate(ts);
  const start = new Date(now);
  start.setHours(0, 0, 0, 0);
  const diff = start.getTime() - d.getTime();
  if (diff <= 0) return 'Today';
  if (diff <= 86_400_000) return 'Yesterday';
  if (diff <= 7 * 86_400_000) return 'Previous 7 days';
  if (diff <= 30 * 86_400_000) return 'Previous 30 days';
  return 'Older';
}

export function ago(ts: number, now = Date.now()): string {
  const seconds = Math.max(0, (now - toDate(ts).getTime()) / 1000);
  if (seconds < 60) return 'just now';
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min ago`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)} h ago`;
  const days = Math.floor(seconds / 86_400);
  return days === 1 ? 'yesterday' : `${days} days ago`;
}

export function until(iso: string | null, now = Date.now()): string | null {
  if (!iso) return null;
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return null;
  const seconds = (t - now) / 1000;
  if (seconds <= 0) return 'unloading';
  if (seconds < 90) return `unloads in ${Math.round(seconds)} s`;
  if (seconds < 5400) return `unloads in ${Math.round(seconds / 60)} min`;
  return `unloads in ${Math.round(seconds / 3600)} h`;
}

export function plural(count: number, one: string, many = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** Arguments of a tool call as indented JSON, the way they are sent. */
export function prettyJson(value: unknown): string {
  try {
    return JSON.stringify(value ?? {}, null, 2);
  } catch {
    return String(value);
  }
}

/** A one-line version of the arguments for table cells. */
export function compactJson(value: unknown): string {
  try {
    return JSON.stringify(value ?? {});
  } catch {
    return String(value);
  }
}

export function imageMime(base64: string): string {
  if (base64.startsWith('iVBOR')) return 'image/png';
  if (base64.startsWith('/9j/')) return 'image/jpeg';
  if (base64.startsWith('R0lG')) return 'image/gif';
  if (base64.startsWith('UklG')) return 'image/webp';
  return 'image/png';
}

export function dataUrl(base64: string): string {
  return base64.startsWith('data:') ? base64 : `data:${imageMime(base64)};base64,${base64}`;
}

/** 839635 -> "840k", 1162011 -> "1.2M". */
export function compact(count: number): string {
  if (count >= 1e6) return `${(count / 1e6).toFixed(count >= 1e7 ? 0 : 1)}M`;
  if (count >= 1e3) return `${(count / 1e3).toFixed(count >= 1e5 ? 0 : 1)}k`;
  return String(count);
}

export function speed(bytesPerSec: number): string {
  if (!bytesPerSec || bytesPerSec <= 0) return '';
  if (bytesPerSec >= 1e6) return `${(bytesPerSec / 1e6).toFixed(1)} MB/s`;
  return `${Math.max(1, Math.round(bytesPerSec / 1e3))} kB/s`;
}

/** Time left for `remaining` bytes at `bytesPerSec`, in plain words. */
export function eta(remaining: number, bytesPerSec: number): string {
  if (!bytesPerSec || bytesPerSec <= 0 || remaining <= 0) return '';
  const seconds = remaining / bytesPerSec;
  if (seconds < 60) return `about ${Math.max(1, Math.round(seconds))} s left`;
  if (seconds < 3600) return `about ${Math.round(seconds / 60)} min left`;
  return `about ${(seconds / 3600).toFixed(1)} h left`;
}
