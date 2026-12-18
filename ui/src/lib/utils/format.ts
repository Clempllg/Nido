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
