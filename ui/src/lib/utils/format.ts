const GIB = 1024 ** 3;
const MIB = 1024 ** 2;

/** Formats a byte count in binary units with one decimal for GB, e.g. `13.5 GB`. */
export function formatBytes(bytes: number): string {
  if (bytes >= GIB) return `${(bytes / GIB).toFixed(1)} GB`;
  if (bytes >= MIB) return `${Math.round(bytes / MIB)} MB`;
  return `${Math.round(bytes / 1024)} KB`;
}

/** Formats a whole number of GB for total RAM (18 GB, 128 GB). */
export function formatMemory(bytes: number): string {
  return `${Math.round(bytes / GIB)} GB`;
}

/** Compact count: `842`, `12.4k`, `1.2M`. */
export function formatCount(n: number): string {
  if (n >= 1_000_000) return `${trimZero((n / 1_000_000).toFixed(1))}M`;
  if (n >= 1_000) return `${trimZero((n / 1_000).toFixed(n >= 100_000 ? 0 : 1))}k`;
  return String(n);
}

function trimZero(s: string): string {
  return s.replace(/\.0$/, '');
}

/** Context length as `4K`, `8K`, `128K`. */
export function formatContext(tokens: number): string {
  return tokens >= 1024 ? `${Math.round(tokens / 1024)}K` : String(tokens);
}

/** Decode speed as `28 t/s`, with a `~` prefix when approximate. */
export function formatSpeed(tokensPerSecond: number | null, approximate = false): string | null {
  if (tokensPerSecond === null) return null;
  const rounded = Math.round(tokensPerSecond);
  return `${approximate ? '~' : ''}${rounded} t/s`;
}

/** Memory size with the `~` prefix used for approximate ratings. */
export function formatApprox(text: string, approximate: boolean): string {
  return approximate ? `~${text}` : text;
}

/** Transfer speed as `12.3 MB/s` (or `850 KB/s`). */
export function formatRate(bytesPerSecond: number): string {
  if (bytesPerSecond >= MIB) return `${(bytesPerSecond / MIB).toFixed(1)} MB/s`;
  return `${Math.round(bytesPerSecond / 1024)} KB/s`;
}

/** Remaining time as `45s`, `3m 20s` or `1h 5m`; `null` when it cannot be estimated. */
export function formatDuration(seconds: number | null): string | null {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) return null;
  const s = Math.max(1, Math.round(seconds));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${s % 60}s`;
  return `${Math.floor(m / 60)}h ${m % 60}m`;
}

/** Seconds left for a transfer, or `null` while the speed is unknown. */
export function remainingSeconds(
  downloaded: number,
  total: number,
  bytesPerSecond: number
): number | null {
  if (bytesPerSecond <= 0) return null;
  return Math.max(0, total - downloaded) / bytesPerSecond;
}

/** Percentage 0-100 of a transfer. */
export function percent(downloaded: number, total: number): number {
  return total > 0 ? Math.min(100, (downloaded / total) * 100) : 0;
}

const relative = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });

/** Relative time such as `3 days ago` or `yesterday`; `null` for a missing date. */
export function formatRelativeTime(ms: number | null, now: number = Date.now()): string | null {
  if (ms === null) return null;
  const seconds = Math.round((ms - now) / 1000);
  const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ['year', 31_536_000],
    ['month', 2_592_000],
    ['day', 86_400],
    ['hour', 3_600],
    ['minute', 60]
  ];
  for (const [unit, size] of units) {
    if (Math.abs(seconds) >= size) return relative.format(Math.round(seconds / size), unit);
  }
  return null;
}

/** A repository name as people read it: without the `-GGUF` packaging suffix. */
export function modelName(name: string): string {
  return name.replace(/[-_]GGUF$/i, '');
}
