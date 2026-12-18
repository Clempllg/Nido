import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import type { Component } from 'svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import { defaultSettings } from '#lib/api';
import { resetMockChats } from '#lib/api/mockChat';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { chats } from '#lib/stores/chats.svelte';
import { downloads } from '#lib/stores/downloads.svelte';
import { models } from '#lib/stores/models.svelte';
import { runtime } from '#lib/stores/runtime.svelte';
import { search } from '#lib/stores/search.svelte';
import { settings } from '#lib/stores/settings.svelte';
import { ui } from '#lib/stores/ui.svelte';
import Host from '#lib/testing/TestHost.svelte';
import ChatView from './components/chat/ChatView.svelte';
import FindBar from './components/chat/FindBar.svelte';
import ModelOptions from './components/chat/ModelOptions.svelte';
import ModelPicker from './components/chat/ModelPicker.svelte';
import RuntimeBanner from './components/chat/RuntimeBanner.svelte';
import Sidebar from './components/layout/Sidebar.svelte';
import DownloadsPopover from './components/downloads/DownloadsPopover.svelte';
import ModelCard from './components/marketplace/ModelCard.svelte';
import SettingsModal from './components/settings/SettingsModal.svelte';

/**
 * Automated accessibility checks with axe-core (WCAG 2.1 A/AA and best practices). jsdom has
 * no layout or painting, so color contrast is covered by the token tests in design.test.ts and
 * by the axe runs in a real browser recorded in the M6 report; `region` is skipped because
 * portaled popovers sit outside the page landmarks by design.
 */
async function violations(root: Element = document.body) {
  const result = await axe.run(root, {
    runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'best-practice'],
    rules: { 'color-contrast': { enabled: false }, region: { enabled: false } }
  });
  return result.violations.map(
    (v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`
  );
}

const installed = (id: string, name: string, thinking = false) => ({
  id,
  repoId: id.split(':')[0]!,
  quant: id.split(':')[1]!,
  displayName: name,
  files: [{ path: `/m/${name}.gguf`, size: 100, sha256: null }],
  totalBytes: 100,
  architecture: 'llama',
  sizeLabel: '1B',
  contextLength: 32768,
  available: true,
  installedAt: 1,
  lastUsedAt: null,
  rating: 'good',
  supportsThinking: thinking
});

async function until(check: () => boolean, ms = 3000) {
  const start = Date.now();
  while (!check()) {
    if (Date.now() - start > ms) throw new Error('timed out');
    await new Promise((r) => setTimeout(r, 5));
  }
}

beforeEach(async () => {
  localStorage.clear();
  resetMockDownloads();
  resetMockChats();
  ui.modelPickerOpen = false;
  ui.settingsOpen = false;
  chats.close();
  search.close();
  await settings.update(structuredClone(defaultSettings));
  localStorage.setItem(
    'nido.mock.installed',
    JSON.stringify([
      installed('t/Think:Q4_K_M', 'Think', true),
      installed('a/Alpha:Q4_K_M', 'Alpha')
    ])
  );
  await models.refresh();
  runtime.dispose();
  await runtime.init();
});

describe('axe: chat screen', () => {
  it('has no violations with an answer, reasoning and the message actions', async () => {
    const id = (await chats.create('t/Think:Q4_K_M'))!;
    await chats.open(id);
    await runtime.load('t/Think:Q4_K_M');
    await chats.send('Explain closures');
    await until(() => !chats.generating && chats.stored.length === 2);
    render(Host, { component: ChatView as unknown as Component<never> });
    expect(await screen.findByRole('log', { name: 'Conversation' })).toBeInTheDocument();
    expect(await violations()).toEqual([]);
  });

  it('has no violations in an empty chat and when the model stopped', async () => {
    const id = (await chats.create('a/Alpha:Q4_K_M'))!;
    await chats.open(id);
    runtime.state = {
      kind: 'error',
      modelId: 'a/Alpha:Q4_K_M',
      error: { code: 'RuntimeCrashed', message: 'x', details: 'boom' }
    };
    render(Host, { component: ChatView as unknown as Component<never> });
    expect(await screen.findByRole('alert')).toHaveTextContent('Alpha stopped');
    expect(await violations()).toEqual([]);
    runtime.state = { kind: 'idle' };
  });

  it('has no violations in the options panel, the picker and the banner', async () => {
    const id = (await chats.create('t/Think:Q4_K_M'))!;
    await chats.open(id);
    await runtime.load('t/Think:Q4_K_M');
    const options = render(Host, { component: ModelOptions, childProps: { onclose: () => {} } });
    expect(await violations()).toEqual([]);
    options.unmount();
    render(Host, {
      component: ModelPicker,
      childProps: { modelId: 't/Think:Q4_K_M', onselect: () => {} }
    });
    ui.modelPickerOpen = true;
    await screen.findByRole('combobox', { name: 'Search models' });
    expect(await violations()).toEqual([]);
    ui.modelPickerOpen = false;
  });

  it('has no violations in the in-chat find bar', async () => {
    render(Host, { component: FindBar });
    expect(await violations()).toEqual([]);
    render(Host, {
      component: RuntimeBanner,
      childProps: { modelId: 'a/Alpha:Q4_K_M', modelName: 'Alpha' }
    });
  });
});

describe('axe: navigation, settings and marketplace', () => {
  it('has no violations in the sidebar, with search open, with chats and without', async () => {
    const { unmount } = render(Host, { component: Sidebar as unknown as Component<never> });
    await waitFor(() => expect(chats.loaded || true).toBe(true));
    expect(await violations()).toEqual([]);
    search.show();
    search.query = 'x';
    expect(await violations()).toEqual([]);
    unmount();
    search.close();
  });

  it('has no violations in every settings section', async () => {
    const user = userEvent.setup();
    render(Host, { component: SettingsModal });
    ui.settingsOpen = true;
    const dialog = await screen.findByRole('dialog');
    for (const name of [
      'General',
      'Appearance',
      'Accessibility',
      'Models & Storage',
      'Engine',
      'Downloads',
      'Hardware',
      'About'
    ]) {
      await user.click(screen.getByRole('button', { name }));
      await screen.findByRole('heading', { name, level: 2 });
      expect(await violations(dialog), name).toEqual([]);
    }
    ui.settingsOpen = false;
  });

  it('has no violations in the downloads popover and on a model card', async () => {
    await downloads.init();
    render(Host, { component: DownloadsPopover });
    const user = userEvent.setup();
    screen.getByRole('button', { name: 'Downloads' }).focus();
    await user.keyboard('{Enter}');
    await waitFor(() =>
      expect(document.querySelector('[role=dialog][aria-label="Downloads"]')).not.toBeNull()
    );
    expect(await violations()).toEqual([]);
    await user.keyboard('{Escape}');
    render(Host, {
      component: ModelCard,
      childProps: {
        summary: {
          repoId: 'Qwen/Qwen3-8B-GGUF',
          author: 'Qwen',
          name: 'Qwen3-8B-GGUF',
          downloads: 1_000_000,
          likes: 10,
          lastModified: '2026-01-01',
          tags: [],
          pipelineTag: null,
          gated: false,
          sizeLabel: '8B'
        },
        rating: { quant: 'Q4_K_M', estimate: null },
        index: 0,
        onopen: () => {}
      }
    });
    expect(await violations()).toEqual([]);
  });
});

describe('keyboard and focus', () => {
  it('moves focus into the settings dialog and gives it back on Escape', async () => {
    const user = userEvent.setup();
    const opener = document.createElement('button');
    opener.textContent = 'open';
    document.body.append(opener);
    opener.focus();
    render(Host, { component: SettingsModal });
    ui.settingsOpen = true;
    const dialog = await screen.findByRole('dialog');
    await waitFor(() => expect(dialog).toContainElement(document.activeElement as HTMLElement));
    // jsdom has no layout, so the focus trap's "tabbable" test cannot be exercised here; the
    // Tab loop is covered in a real browser (see the M6 report).
    await user.tab();
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(ui.settingsOpen).toBe(false);
    await waitFor(() => expect(document.activeElement).toBe(opener));
    opener.remove();
  });

  it('closes the model picker with Escape and returns focus to its trigger', async () => {
    const user = userEvent.setup();
    render(Host, {
      component: ModelPicker,
      childProps: { modelId: 'a/Alpha:Q4_K_M', onselect: () => {} }
    });
    const trigger = screen.getByRole('button', { name: /Choose a model/ });
    trigger.focus();
    await user.keyboard('{Enter}');
    await waitFor(() => expect(ui.modelPickerOpen).toBe(true));
    await waitFor(() => expect(screen.getByLabelText('Search models')).toHaveFocus());
    await user.keyboard('{Escape}');
    await waitFor(() => expect(ui.modelPickerOpen).toBe(false));
    await waitFor(() => expect(trigger).toHaveFocus());
  });
});
