import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { defaultSettings } from '#lib/api';
import { settings } from '#lib/stores/settings.svelte';
import { ui } from '#lib/stores/ui.svelte';
import SettingsModal from './SettingsModal.svelte';
import AccessibilitySection from './sections/AccessibilitySection.svelte';
import AppearanceSection from './sections/AppearanceSection.svelte';
import Host from '#lib/testing/TestHost.svelte';
import AboutSection from './sections/AboutSection.svelte';

beforeEach(async () => {
  localStorage.clear();
  await settings.update(structuredClone(defaultSettings));
});

describe('Appearance section', () => {
  it('changing the theme and accent updates the settings store', async () => {
    const user = userEvent.setup();
    render(AppearanceSection);
    await user.click(screen.getByRole('radio', { name: 'Dark' }));
    expect(settings.value.appearance.theme).toBe('dark');
    await user.click(screen.getByRole('radio', { name: 'Pink' }));
    expect(settings.value.appearance.accentColor).toBe('pink');
    await user.click(screen.getByRole('radio', { name: 'Compact' }));
    expect(settings.value.appearance.density).toBe('compact');
  });
});

describe('Accessibility section', () => {
  it('toggles contrast and text size', async () => {
    const user = userEvent.setup();
    render(AccessibilitySection);
    await user.click(screen.getByRole('switch', { name: 'Increase contrast' }));
    expect(settings.value.accessibility.increaseContrast).toBe(true);
    await user.click(screen.getByRole('radio', { name: 'XL' }));
    expect(settings.value.accessibility.textSize).toBe('xl');
    await user.click(screen.getByRole('radio', { name: 'On' }));
    expect(settings.value.accessibility.reduceMotion).toBe('on');
  });
});

describe('About section', () => {
  it('opens the third-party notices', async () => {
    const user = userEvent.setup();
    render(Host, { component: AboutSection });
    await user.click(screen.getByRole('button', { name: 'View notices' }));
    expect(await screen.findByTestId('notices-text')).toHaveTextContent('Third-party notices');
  });
});

describe('Settings modal sections', () => {
  beforeEach(() => {
    ui.settingsOpen = false;
    ui.settingsSection = 'general';
  });

  it('restores the last viewed section from the persisted settings', async () => {
    await settings.update({ ui: { lastSettingsSection: 'engine' } });
    ui.restore();
    expect(ui.settingsSection).toBe('engine');
  });

  it('falls back to General when the stored section is unknown', async () => {
    await settings.update({ ui: { lastSettingsSection: 'nope' } });
    ui.restore();
    expect(ui.settingsSection).toBe('general');
  });

  it('maps the removed Downloads section to Models & Storage', async () => {
    await settings.update({ ui: { lastSettingsSection: 'downloads' } });
    ui.restore();
    expect(ui.settingsSection).toBe('models');
  });

  it('lets a requested section win over the restored one', async () => {
    await settings.update({ ui: { lastSettingsSection: 'engine' } });
    ui.restore();
    ui.openSettings('about');
    expect(ui.settingsSection).toBe('about');
    expect(settings.value.ui.lastSettingsSection).toBe('about');
  });

  it('names the dialog after the visible section', async () => {
    const user = userEvent.setup();
    render(Host, { component: SettingsModal });
    ui.openSettings('appearance');
    expect(await screen.findByRole('dialog', { name: 'Settings — Appearance' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Hardware' }));
    expect(await screen.findByRole('dialog', { name: 'Settings — Hardware' })).toBeVisible();
  });

  it('keeps the download settings inside Models & Storage', async () => {
    render(Host, { component: SettingsModal });
    ui.openSettings('models');
    expect(await screen.findByText('Hugging Face token')).toBeVisible();
    expect(screen.getByRole('radiogroup', { name: /concurrent/i })).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Downloads' })).toBeNull();
  });
});
