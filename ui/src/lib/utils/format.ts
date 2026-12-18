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
