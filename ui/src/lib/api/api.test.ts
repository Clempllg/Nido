import { beforeEach, describe, expect, it } from 'vitest';
import {
  call,
  defaultSettings,
  getHardwareProfile,
  getSettings,
  mergeSettings,
  toAppError,
  updateSettings
} from './index';

beforeEach(() => localStorage.clear());

describe('toAppError', () => {
  it('keeps AppError payloads', () => {
    const err = { code: 'OutOfMemory', message: 'oom', details: null } as const;
    expect(toAppError(err)).toEqual(err);
  });

  it('wraps unknown failures', () => {
    expect(toAppError(new Error('boom'))).toEqual({
      code: 'Unknown',
      message: 'boom',
      details: null
    });
    expect(toAppError('text').message).toBe('text');
  });
});

describe('mergeSettings', () => {
  it('merges nested objects without touching siblings', () => {
    const next = mergeSettings(defaultSettings, { appearance: { theme: 'dark' } });
    expect(next.appearance).toEqual({ ...defaultSettings.appearance, theme: 'dark' });
    expect(next.accessibility).toEqual(defaultSettings.accessibility);
    expect(defaultSettings.appearance.theme).toBe('system');
  });

  it('replaces scalars and null', () => {
    const base = mergeSettings(defaultSettings, { general: { defaultModelId: 'a:b' } });
    expect(base.general.defaultModelId).toBe('a:b');
    expect(
      mergeSettings(base, { general: { defaultModelId: null } }).general.defaultModelId
    ).toBeNull();
  });
});

describe('browser fallback (outside Tauri)', () => {
  it('serves defaults then persists updates', async () => {
    expect(await getSettings()).toEqual(defaultSettings);
    const saved = await updateSettings({ accessibility: { textSize: 'xl' } });
    expect(saved.accessibility.textSize).toBe('xl');
    expect((await getSettings()).accessibility.textSize).toBe('xl');
  });

  it('returns a hardware profile', async () => {
    const profile = await getHardwareProfile();
    expect(profile.machineName).toBe('Browser preview');
    expect(profile.chipName).toBe('Simulated processor');
    expect(profile.osName).toBe('Unknown');
  });

  it('rejects unknown commands with an AppError', async () => {
    await expect(call('nope')).rejects.toMatchObject({ code: 'Unknown' });
  });
});
