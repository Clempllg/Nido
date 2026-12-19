import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import * as api from '#lib/api';
import { reduced } from '#lib/motion';
import { applyAppearance } from './appearance';
import { hardware } from './hardware.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

beforeEach(async () => {
  localStorage.clear();
  vi.restoreAllMocks();
  await settings.update(structuredClone(api.defaultSettings));
});

afterEach(() => {
  settings.onError(() => {});
});

describe('settings store', () => {
  it('loads from the backend', async () => {
    await api.updateSettings({ appearance: { accentColor: 'pink' } });
    await settings.load();
    expect(settings.loaded).toBe(true);
    expect(settings.value.appearance.accentColor).toBe('pink');
  });

  it('updates optimistically and persists', async () => {
    const pending = settings.update({ appearance: { theme: 'dark' } });
    expect(settings.value.appearance.theme).toBe('dark'); // before the backend answers
    await pending;
    expect((await api.getSettings()).appearance.theme).toBe('dark');
  });

  it('keeps the reduced-motion flag in sync', async () => {
    await settings.update({ accessibility: { reduceMotion: 'on' } });
    expect(reduced.setting).toBe('on');
    expect(reduced.current).toBe(true);
    await settings.update({ accessibility: { reduceMotion: 'off' } });
    expect(reduced.current).toBe(false);
  });

  it('rolls back and reports when the backend rejects a change', async () => {
    const onError = vi.fn();
    settings.onError(onError);
    vi.spyOn(localStorage.__proto__, 'setItem').mockImplementation(() => {
      throw new Error('disk full');
    });
    await settings.update({ appearance: { density: 'compact' } });
    expect(settings.value.appearance.density).toBe('comfortable');
    expect(onError).toHaveBeenCalledOnce();
  });

  it('applies rapid successive updates in order', async () => {
    await Promise.all([
      settings.update({ accessibility: { textSize: 'l' } }),
      settings.update({ accessibility: { textSize: 'xl' } }),
      settings.update({ appearance: { accentColor: 'green' } })
    ]);
    expect(settings.value.accessibility.textSize).toBe('xl');
    expect((await api.getSettings()).accessibility.textSize).toBe('xl');
    expect((await api.getSettings()).appearance.accentColor).toBe('green');
  });
});

describe('applyAppearance', () => {
  it('mirrors settings onto data attributes', () => {
    const root = document.createElement('html');
    const s = api.mergeSettings(api.defaultSettings, {
      appearance: { theme: 'dark', accentColor: 'orange', density: 'compact' },
      accessibility: { increaseContrast: true, textSize: 'xl', alwaysShowFocusRing: true }
    });
    applyAppearance(root, s, true);
    expect(root.dataset).toMatchObject({
      theme: 'dark',
      accent: 'orange',
      density: 'compact',
      contrast: 'more',
      textSize: 'xl',
      reduceMotion: 'true',
      focusRing: 'always'
    });
    expect(JSON.parse(localStorage.getItem('nido.appearance') ?? '{}').theme).toBe('dark');
  });

  it('uses neutral values by default', () => {
    const root = document.createElement('html');
    applyAppearance(root, api.defaultSettings, false);
    expect(root.dataset).toMatchObject({
      contrast: 'normal',
      reduceMotion: 'false',
      focusRing: 'auto'
    });
  });
});

describe('ui store', () => {
  it('persists the last settings section', async () => {
    ui.setSettingsSection('hardware');
    expect(ui.settingsSection).toBe('hardware');
    await settings.update({});
    expect((await api.getSettings()).ui.lastSettingsSection).toBe('hardware');
  });

  it('toggles and persists the sidebar', async () => {
    ui.toggleSidebar();
    expect(ui.sidebarCollapsed).toBe(true);
    ui.toggleSidebar();
    expect(ui.sidebarCollapsed).toBe(false);
  });

  it('auto-dismisses toasts after 4 seconds', () => {
    vi.useFakeTimers();
    ui.toast('Saved', 'success');
    expect(ui.toasts).toHaveLength(1);
    vi.advanceTimersByTime(3999);
    expect(ui.toasts).toHaveLength(1);
    vi.advanceTimersByTime(2);
    expect(ui.toasts).toHaveLength(0);
    vi.useRealTimers();
  });
});

describe('hardware store', () => {
  it('loads the profile and rescans', async () => {
    await hardware.load();
    expect(hardware.profile?.machineName).toBe('Browser preview');
    expect(await hardware.rescan()).toBe(true);
    expect(hardware.error).toBeNull();
  });
});

describe('applyAppearance reduce transparency', () => {
  it('mirrors the OS flag', () => {
    const root = document.createElement('html');
    applyAppearance(root, api.defaultSettings, false, true);
    expect(root.dataset.reduceTransparency).toBe('true');
    applyAppearance(root, api.defaultSettings, false);
    expect(root.dataset.reduceTransparency).toBe('false');
  });
});
