import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import type { Component } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { defaultSettings, type ProviderModel } from '#lib/api';
import { resetMockChats } from '#lib/api/mockChat';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { resetMockProviders } from '#lib/api/mockProviders';
import { chats } from '#lib/stores/chats.svelte';
import { models } from '#lib/stores/models.svelte';
import { providers } from '#lib/stores/providers.svelte';
import { runtime } from '#lib/stores/runtime.svelte';
import { settings } from '#lib/stores/settings.svelte';
import { ui } from '#lib/stores/ui.svelte';
import Host from '#lib/testing/TestHost.svelte';
import ChatView from '../chat/ChatView.svelte';
import ModelOptions from '../chat/ModelOptions.svelte';
import ModelPicker from '../chat/ModelPicker.svelte';
import InstalledRow from '../marketplace/InstalledRow.svelte';
import SettingsModal from '../settings/SettingsModal.svelte';
import ProvidersSection from '../settings/sections/ProvidersSection.svelte';

const installed = (id: string, name: string) => ({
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
  supportsThinking: false,
  source: 'nido'
});

async function violations(root: Element = document.body) {
  const result = await axe.run(root, {
    runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'best-practice'],
    rules: { 'color-contrast': { enabled: false }, region: { enabled: false } }
  });
  return result.violations.map(
    (v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`
  );
}

// Floating UI hides the popover in jsdom (no layout): hidden nodes have no accessible name, so
// they are found by role and text instead.
async function findMenu() {
  await until(() => screen.queryAllByRole('menu', { hidden: true }).length > 0);
  return screen.getAllByRole('menu', { hidden: true })[0]!;
}

async function findOption(text: string) {
  await until(() =>
    screen.queryAllByRole('option', { hidden: true }).some((o) => o.textContent?.includes(text))
  );
  return screen
    .getAllByRole('option', { hidden: true })
    .find((o) => o.textContent?.includes(text))!;
}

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
  resetMockProviders();
  providers.items = [];
  providers.detected = [];
  providers.modelsById = {};
  providers.modelsState = {};
  providers.modelsError = {};
  providers.pickerId = null;
  providers.form = null;
  ui.modelPickerOpen = false;
  ui.settingsOpen = false;
  chats.close();
  await settings.update(structuredClone(defaultSettings));
  localStorage.setItem(
    'nido.mock.installed',
    JSON.stringify([installed('a/Alpha:Q4_K_M', 'Alpha'), installed('b/Beta:Q4_K_M', 'Beta')])
  );
  await models.refresh();
  runtime.dispose();
  await runtime.init();
});

describe('providers store', () => {
  it('adds, disables and removes a provider', async () => {
    const added = await providers.add({
      kind: 'ollama',
      name: null,
      baseUrl: null,
      apiKey: 'secret',
      enabled: true
    });
    expect(added).toMatchObject({ name: 'Ollama', baseUrl: 'http://127.0.0.1:11434' });
    expect(added?.hasApiKey).toBe(true);
    // The key itself never reaches the UI state.
    expect(JSON.stringify(providers.items)).not.toContain('secret');
    await providers.update(added!.id, { enabled: false });
    expect(providers.enabled).toEqual([]);
    expect(await providers.remove(added!.id)).toBe(true);
    expect(providers.items).toEqual([]);
  });

  it('detects Ollama and suggests it until it is added', async () => {
    await providers.detect();
    expect(providers.suggestions.map((d) => d.name)).toEqual(['Ollama']);
    await providers.add({ kind: 'ollama', name: null, baseUrl: null, apiKey: null, enabled: true });
    await until(() => providers.suggestions.length === 0);
  });

  it('records an unreachable server as an error state', async () => {
    const p = (await providers.add({
      kind: 'ollama',
      name: 'Far',
      baseUrl: 'http://10.9.9.9:11434',
      apiKey: null,
      enabled: true
    }))!;
    await providers.loadModels(p.id);
    expect(providers.modelsState[p.id]).toBe('error');
    expect(providers.modelsError[p.id]?.code).toBe('ProviderUnreachable');
  });
});

describe('ModelPicker provider switch', () => {
  async function open(providerId: string | null = null, modelId = 'a/Alpha:Q4_K_M') {
    const onselect = vi.fn();
    const onselectProvider = vi.fn();
    render(Host, {
      component: ModelPicker,
      childProps: { modelId, providerId, onselect, onselectProvider }
    });
    ui.modelPickerOpen = true;
    const search = await screen.findByRole('combobox', { name: 'Search models' });
    return { onselect, onselectProvider, search, user: userEvent.setup() };
  }

  it('shows the provider logo and name in the footer instead of "Get More Models"', async () => {
    await open();
    const button = await screen.findByRole('button', { name: /Provider: Nido/ });
    expect(button).toHaveTextContent('Nido');
    expect(button.querySelector('[data-logo="nido"]')).not.toBeNull();
    expect(screen.queryByText('Get More Models')).not.toBeInTheDocument();
  });

  it('switches to Ollama, lists its models and selects one', async () => {
    await providers.add({ kind: 'ollama', name: null, baseUrl: null, apiKey: null, enabled: true });
    const { onselectProvider, user } = await open();
    const btn = await screen.findByRole('button', { name: /Provider: Nido/ });
    await user.click(btn);
    const menu = await findMenu();
    expect(
      within(menu)
        .getAllByRole('menuitemradio', { hidden: true })
        .map((i) => i.textContent?.replace(/\s+/g, ' ').trim())
    ).toEqual(['Nido No model loaded', 'Ollama Not checked yet']);
    await user.click(
      within(menu)
        .getAllByRole('menuitemradio', { hidden: true })
        .find((i) => i.textContent?.includes('Ollama'))!
    );
    await until(() => !!document.querySelector('button[aria-label^="Provider: Ollama"]'));
    const button = document.querySelector('button[aria-label^="Provider: Ollama"]')!;
    expect(button.querySelector('[data-logo="ollama"]')).not.toBeNull();
    await user.click(await findOption('llama3.2:3b'));
    expect(onselectProvider).toHaveBeenCalledWith(providers.items[0]!.id, 'llama3.2:3b');
    expect(ui.modelPickerOpen).toBe(false);
  });

  it('explains an unreachable provider and offers a retry', async () => {
    const p = (await providers.add({
      kind: 'ollama',
      name: 'Far',
      baseUrl: 'http://10.9.9.9:11434',
      apiKey: null,
      enabled: true
    }))!;
    providers.pickerId = p.id;
    await open(p.id, 'x');
    const error = await screen.findByTestId('provider-error');
    expect(error).toHaveTextContent('Far is not reachable.');
    expect(within(error).getByRole('button', { name: 'Try Again' })).toBeInTheDocument();
  });

  it('uses safe DOM ids for models whose ids contain spaces, slashes and colons', async () => {
    const p = (await providers.add({
      kind: 'ollama',
      name: 'Odd',
      baseUrl: null,
      apiKey: null,
      enabled: true
    }))!;
    providers.pickerId = p.id;
    const { onselectProvider, search, user } = await open(p.id, 'x');
    await screen.findAllByRole('option');
    const odd = 'org/My Model:7b q4';
    providers.modelsById[p.id] = [{ id: odd, displayName: 'My Model' } as ProviderModel];
    const option = await screen.findByRole('option', { name: /My Model/ });
    expect(option.id).toMatch(/^[\w-]+$/);
    expect(search.getAttribute('aria-activedescendant')).toBe(option.id);
    await user.click(search);
    await user.keyboard('{Enter}');
    expect(onselectProvider).toHaveBeenCalledWith(p.id, odd);
  });

  it('keeps a way to get models in the empty Nido list', async () => {
    localStorage.setItem('nido.mock.installed', '[]');
    await models.refresh();
    await open(null, '');
    expect(await screen.findByText('No models installed yet.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Get More Models' })).toBeInTheDocument();
  });

  it('has no axe violations with the provider menu open', async () => {
    await providers.add({ kind: 'ollama', name: null, baseUrl: null, apiKey: null, enabled: true });
    const { user } = await open();
    await user.click(await screen.findByRole('button', { name: /Provider: Nido/ }));
    await findMenu();
    expect(await violations()).toEqual([]);
  });
});

describe('chats on a provider', () => {
  it('remembers provider and model, adds a divider on switch and hides load options', async () => {
    const p = (await providers.add({
      kind: 'ollama',
      name: null,
      baseUrl: null,
      apiKey: null,
      enabled: true
    }))!;
    const id = (await chats.create(undefined, p.id))!;
    await chats.open(id);
    expect(chats.providerId).toBe(p.id);
    await chats.selectProviderModel(p.id, 'llama3.2:3b');
    // No Nido model has to be loaded for an external chat.
    expect(await chats.send('Hello')).toBe(true);
    await until(() => !chats.generating && chats.stored.length === 2);
    expect(chats.stored[1]).toMatchObject({ role: 'assistant', modelId: 'llama3.2:3b' });
    expect(runtime.state.kind).toBe('idle');
    await chats.selectProviderModel(p.id, 'qwen3:8b');
    expect(chats.stored.at(-1)).toMatchObject({
      role: 'event',
      content: 'Ollama \u00b7 qwen3:8b'
    });

    render(Host, { component: ModelOptions, childProps: { onclose: () => {} } });
    expect(await screen.findByTestId('external-note')).toHaveTextContent('Ollama decides');
    expect(screen.queryByText('Context length')).not.toBeInTheDocument();
    // Sampling options and the system prompt remain.
    expect(screen.getByRole('textbox', { name: 'System prompt' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Sampling' })).toBeInTheDocument();
  });

  it('moving back to Nido clears the provider', async () => {
    const p = (await providers.add({
      kind: 'ollama',
      name: null,
      baseUrl: null,
      apiKey: null,
      enabled: true
    }))!;
    const id = (await chats.create('llama3.2:3b', p.id))!;
    await chats.open(id);
    await chats.selectModel('a/Alpha:Q4_K_M');
    expect(chats.providerId).toBeNull();
    expect(chats.modelId).toBe('a/Alpha:Q4_K_M');
  });

  it('lets an external chat send without a loaded model', async () => {
    const p = (await providers.add({
      kind: 'ollama',
      name: null,
      baseUrl: null,
      apiKey: null,
      enabled: true
    }))!;
    await providers.refresh();
    const id = (await chats.create('llama3.2:3b', p.id))!;
    await chats.open(id);
    render(Host, { component: ChatView as unknown as Component<never> });
    const box = await screen.findByRole('textbox', { name: 'Message' });
    expect(box).not.toBeDisabled();
    expect(box).toHaveAttribute('placeholder', 'Message llama3.2:3b');
  });
});

describe('Settings > Providers', () => {
  it('puts "Add Provider" at the top right of the section, level with the title', async () => {
    const user = userEvent.setup();
    render(Host, { component: SettingsModal as unknown as Component<never> });
    ui.openSettings('providers');
    const add = await screen.findByRole('button', { name: 'Add Provider' });
    const heading = screen.getByRole('heading', { level: 2, name: 'Providers' });
    // Same header row as the section title.
    expect(add.parentElement).toBe(heading.parentElement);
    expect(heading.parentElement).toHaveClass('justify-between');
    await user.click(add);
    expect(await screen.findByTestId('provider-form')).toBeInTheDocument();
  });

  it('lists detected providers with status and model count and adds them in one click', async () => {
    const user = userEvent.setup();
    render(Host, { component: ProvidersSection });
    const detected = await screen.findByRole('list', { name: 'Detected on this computer' });
    const ollama = await within(detected).findByText('Ollama');
    const row = ollama.closest('li')!;
    await waitFor(() => expect(row).toHaveTextContent('Running'));
    expect(row).toHaveTextContent('3 models');
    expect(row).toHaveTextContent('http://127.0.0.1:11434');
    await user.click(within(row).getByRole('button', { name: 'Add Ollama' }));
    const list = await screen.findByRole('list', { name: 'Providers' });
    expect(await within(list).findByText('Ollama')).toBeInTheDocument();
    expect(await within(row).findByText('Added')).toBeInTheDocument();
  });

  it('adds a provider through the form, tests it and warns about a network address', async () => {
    const user = userEvent.setup();
    render(Host, { component: ProvidersSection });
    providers.openAdd();
    const form = await screen.findByTestId('provider-form');
    await user.click(within(form).getByRole('radio', { name: 'OpenAI-Compatible Server' }));
    const address = within(form).getByLabelText(/Address/);
    expect(address).toHaveValue('http://127.0.0.1:1234');
    expect(within(form).queryByTestId('privacy-note')).not.toBeInTheDocument();
    await user.clear(address);
    await user.type(address, '192.168.1.20:1234/v1');
    expect(await within(form).findByTestId('privacy-note')).toHaveTextContent(
      'sent over the network to 192.168.1.20:1234'
    );
    await user.type(within(form).getByLabelText(/API key/), 'sk-local');
    await user.click(within(form).getByRole('button', { name: 'Test Connection' }));
    expect(await within(form).findByText(/Connected in/)).toBeInTheDocument();
    await user.click(within(form).getByRole('button', { name: 'Add Provider' }));
    await until(() => providers.items.length === 1);
    expect(providers.items[0]).toMatchObject({
      kind: 'openai-compatible',
      baseUrl: 'http://192.168.1.20:1234',
      hasApiKey: true,
      isLoopback: false
    });
    await waitFor(() => expect(screen.queryByTestId('provider-form')).not.toBeInTheDocument());
  });

  it('shows a clear error when the connection test fails', async () => {
    const user = userEvent.setup();
    render(Host, { component: ProvidersSection });
    providers.openAdd();
    const form = await screen.findByTestId('provider-form');
    const address = within(form).getByLabelText(/Address/);
    await user.clear(address);
    await user.type(address, 'http://10.0.0.99:11434');
    await user.click(within(form).getByRole('button', { name: 'Test Connection' }));
    expect(await within(form).findByText('Could not connect.')).toBeInTheDocument();
  });

  it('removes a provider after confirmation', async () => {
    const user = userEvent.setup();
    await providers.add({ kind: 'ollama', name: null, baseUrl: null, apiKey: null, enabled: true });
    render(Host, { component: ProvidersSection });
    await user.click(await screen.findByRole('button', { name: 'Remove Ollama' }));
    expect(await screen.findByText('Remove Ollama?')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Remove' }));
    await until(() => providers.items.length === 0);
  });

  it('has no axe violations (list, detected servers, form, import)', async () => {
    await providers.add({ kind: 'ollama', name: null, baseUrl: null, apiKey: null, enabled: true });
    render(Host, { component: ProvidersSection });
    providers.openAdd();
    await screen.findByTestId('provider-form');
    await screen.findByRole('list', { name: 'Providers' });
    expect(await violations()).toEqual([]);
  });
});

describe('Import existing models', () => {
  it('scans, lists source / quant / size / rating, imports the selection', async () => {
    const user = userEvent.setup();
    render(Host, { component: ProvidersSection });
    await user.click(await screen.findByRole('button', { name: 'Scan for Existing Models' }));
    const list = await screen.findByRole('list', { name: 'Models found on this computer' });
    const rows = within(list).getAllByRole('listitem');
    expect(rows).toHaveLength(4);
    const llama = rows.find((r) => r.textContent?.includes('llama3.2:3b'))!;
    expect(llama).toHaveTextContent('Ollama');
    expect(llama).toHaveTextContent('Q4_K_M');
    expect(llama).toHaveTextContent('Good');
    const importButton = screen.getByRole('button', { name: /^Import 0 Models$/ });
    expect(importButton).toBeDisabled();
    await user.click(within(llama).getByRole('checkbox', { name: 'Select llama3.2:3b' }));
    await user.click(screen.getByRole('button', { name: 'Import 1 Model' }));
    await until(() => models.items.some((m) => m.source === 'ollama'));
    const imported = models.items.find((m) => m.source === 'ollama')!;
    expect(imported.files[0]!.path).toBe('/Users/you/.ollama/models/blobs/sha256-aaa');
    // The file was registered in place; the list now marks it as imported.
    const again = await screen.findByRole('list', { name: 'Models found on this computer' });
    await waitFor(() =>
      expect(
        within(again)
          .getAllByRole('listitem')
          .find((r) => r.textContent?.includes('llama3.2:3b'))
      ).toHaveTextContent('Imported')
    );
  });

  it('shows the source of an imported model and says "Remove from Nido"', async () => {
    const model = { ...installed('ollama:ollama/x:Q4_K_M', 'x'), source: 'ollama' } as never;
    render(Host, {
      component: InstalledRow as unknown as Component<never>,
      childProps: { model, onchat: () => {}, onreveal: () => {}, ondelete: () => {} }
    });
    expect(screen.getByText('Ollama')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Remove from Nido' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Delete' })).not.toBeInTheDocument();
  });

  it.each([
    ['MacIntel', 'Reveal in Finder'],
    ['Win32', 'Reveal in File Explorer'],
    ['Linux x86_64', 'Reveal in file manager']
  ])('uses the file manager label for %s', (platform, label) => {
    const detected = vi.spyOn(navigator, 'platform', 'get').mockReturnValue(platform);
    try {
      render(Host, {
        component: InstalledRow as unknown as Component<never>,
        childProps: {
          model: installed('gguf/example:Q4_K_M', 'Example'),
          onchat: () => {},
          onreveal: () => {},
          ondelete: () => {}
        }
      });
      expect(screen.getByRole('button', { name: label })).toBeInTheDocument();
    } finally {
      detected.mockRestore();
    }
  });
});
