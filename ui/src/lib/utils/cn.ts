type ClassValue =
  string | number | bigint | boolean | null | undefined | ClassValue[] | Record<string, unknown>;

/** Joins class names, skipping falsy values and flattening arrays/objects (like `clsx`). */
export function cn(...parts: ClassValue[]): string {
  const out: string[] = [];
  const walk = (value: ClassValue) => {
    if (!value) return;
    if (typeof value === 'string' || typeof value === 'number') out.push(String(value));
    else if (Array.isArray(value)) value.forEach(walk);
    else
      for (const [key, on] of Object.entries(value)) {
        if (on) out.push(key);
      }
  };
  parts.forEach(walk);
  return out.join(' ');
}
