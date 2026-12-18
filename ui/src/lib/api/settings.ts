import { call } from './client';
import type { Settings } from './types/Settings';

/** Recursive partial used for `update_settings` patches. */
export type DeepPartial<T> = {
  [K in keyof T]?: T[K] extends object ? DeepPartial<T[K]> : T[K];
};

export type SettingsPatch = DeepPartial<Settings>;

export function getSettings(): Promise<Settings> {
  return call<Settings>('get_settings');
}

export function updateSettings(patch: SettingsPatch): Promise<Settings> {
  return call<Settings>('update_settings', { patch });
}

/** Deep merge matching the backend's patch semantics (objects merge, everything else replaces). */
export function mergeSettings(base: Settings, patch: SettingsPatch): Settings {
  return merge(base, patch) as Settings;
}

function merge(base: unknown, patch: unknown): unknown {
  if (isPlainObject(base) && isPlainObject(patch)) {
    const out: Record<string, unknown> = { ...base };
    for (const [key, value] of Object.entries(patch)) out[key] = merge(base[key], value);
    return out;
  }
  return patch;
}

function isPlainObject(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}
