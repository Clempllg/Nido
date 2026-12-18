import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { defaultSettings } from '#lib/api';
import { settings } from '#lib/stores/settings.svelte';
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
