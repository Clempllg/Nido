import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { defaultSettings } from '#lib/api';
import { resetMockChats } from '#lib/api/mockChat';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { chats, type UiMessage } from '#lib/stores/chats.svelte';
import { models } from '#lib/stores/models.svelte';
import { runtime } from '#lib/stores/runtime.svelte';
import { search } from '#lib/stores/search.svelte';
import { settings } from '#lib/stores/settings.svelte';
import { ui } from '#lib/stores/ui.svelte';
import Host from '#lib/testing/TestHost.svelte';
import EngineSection from '../settings/sections/EngineSection.svelte';
import ChatView from './ChatView.svelte';
import FindBar from './FindBar.svelte';
import MessageItem from './MessageItem.svelte';
import ModelOptions from './ModelOptions.svelte';
import ModelPicker from './ModelPicker.svelte';
import RuntimeBanner from './RuntimeBanner.svelte';
import SearchResults from '../layout/SearchResults.svelte';
import SidebarSearch from '../layout/SidebarSearch.svelte';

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

const answer = (over: Partial<UiMessage> = {}): UiMessage => ({
  id: 'm1',
  chatId: 'c1',
  role: 'assistant',
  content: 'Hello there',
  reasoning: null,
  modelId: 'a/Alpha:Q4_K_M',
  optionsSnapshot: null,
  tokensPerSecond: null,
  tokenCount: null,
  promptTokenCount: null,
  generatedTokenCount: null,
  status: 'complete',
  createdAt: 1,
  reasoningMs: null,
  ...over
});

beforeEach(async () => {
  localStorage.clear();
  resetMockDownloads();
  resetMockChats();
  vi.restoreAllMocks();
  ui.modelPickerOpen = false;
  chats.close();
  search.close();
  await settings.update(structuredClone(defaultSettings));
  localStorage.setItem(
    'nido.mock.installed',
    JSON.stringify([
      installed('a/Alpha:Q4_K_M', 'Alpha'),
      installed('b/Beta:Q4_K_M', 'Beta'),
      installed('t/Think:Q4_K_M', 'Think', true)
    ])
  );
  await models.refresh();
});

describe('MessageItem', () => {
  it('shows generation speed when an answer completes', async () => {
    const message = answer({ tokensPerSecond: 42.5, streaming: true });
    const { rerender } = render(Host, { component: MessageItem, childProps: { message } });
    expect(screen.queryByText('42.5 tok/s')).toBeNull();

    await rerender({ childProps: { message: { ...message, streaming: false } } });
    expect(screen.getByText('42.5 tok/s')).toBeVisible();

    await rerender({
      childProps: { message: answer({ tokensPerSecond: 42.5, status: 'stopped' }) }
    });
    expect(screen.queryByText('42.5 tok/s')).toBeNull();

    await rerender({ childProps: { message: answer() } });
    expect(screen.queryByText(/tok\/s/)).toBeNull();
  });

  it('lets the reader inspect the actual excerpts selected for an answer', async () => {
    render(Host, {
      component: MessageItem,
      childProps: {
        message: answer({
          documents: [{ name: 'manual.pdf', sections: [{ page: 2, text: 'Replace the filter.' }] }]
        })
      }
    });
    const summary = screen.getByText('Selected sources');
    expect(summary.parentElement).not.toHaveAttribute('open');
    await userEvent.click(summary);
    expect(summary.parentElement).toHaveAttribute('open');
    expect(screen.getByText('manual.pdf, page 2')).toBeVisible();
    expect(screen.getByText('Replace the filter.')).toBeVisible();
  });

  it('updates the generated token count while the reasoning is collapsed', async () => {
    const message = answer({
      streaming: true,
      content: '',
      reasoning: 'Let me think',
      generatedTokenCount: 4
    });
    const { rerender } = render(Host, { component: MessageItem, childProps: { message } });
    const usage = screen.getByRole('list', { name: 'Token usage' });
    expect(usage).toHaveTextContent('Generated tokens: 4');
    expect(screen.getByRole('button', { expanded: false })).toBeVisible();
    await rerender({ childProps: { message: { ...message, generatedTokenCount: 12 } } });
    expect(usage).toHaveTextContent('Generated tokens: 12');
  });

  it('displays the reported token counts even when the model information is unavailable', () => {
    render(Host, {
      component: MessageItem,
      childProps: {
        message: answer({ modelId: null, promptTokenCount: 1234, generatedTokenCount: 0 })
      }
    });
    const usage = screen.getByRole('list', { name: 'Token usage' });
    expect(usage).toHaveTextContent('Prompt tokens: 1,234');
    expect(usage).toHaveTextContent('Generated tokens: 0');
  });

  it('omits token usage when only a legacy generation count is stored', () => {
    render(Host, {
      component: MessageItem,
      childProps: { message: answer({ tokenCount: 9 }) }
    });
    expect(screen.queryByRole('list', { name: 'Token usage' })).toBeNull();
  });

  it('shows "Thought for Ns" from the stored duration and "Thoughts" without one', async () => {
    const user = userEvent.setup();
    const { unmount } = render(Host, {
      component: MessageItem,
      childProps: { message: answer({ reasoning: 'hmm', reasoningMs: 12_400 }) }
    });
    const toggle = screen.getByRole('button', { name: 'Thought for 12s' });
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await user.click(toggle);
    expect(toggle).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByLabelText('Reasoning')).toHaveTextContent('hmm');
    unmount();
    render(Host, {
      component: MessageItem,
      childProps: { message: answer({ reasoning: 'hmm', reasoningMs: null }) }
    });
    expect(screen.getByRole('button', { name: 'Thoughts' })).toBeInTheDocument();
  });

  it('renders only PNG and JPEG data URLs as images, with numbered names', () => {
    render(Host, {
      component: MessageItem,
      childProps: {
        message: answer({
          role: 'user',
          images: [
            'data:image/png;base64,AAAA',
            'https://example.com/x.png',
            'data:image/svg+xml;base64,AAAA'
          ]
        })
      }
    });
    expect(screen.getByRole('img', { name: 'Attached image 1' })).toBeInTheDocument();
    expect(screen.getAllByRole('img')).toHaveLength(1);
    expect(screen.getAllByText('Image unavailable')).toHaveLength(2);
  });

  it('offers Regenerate only on the last answer', () => {
    const { unmount } = render(Host, {
      component: MessageItem,
      childProps: { message: answer(), canRegenerate: false }
    });
    expect(screen.queryByRole('button', { name: 'Regenerate' })).toBeNull();
    unmount();
    render(Host, {
      component: MessageItem,
      childProps: { message: answer(), canRegenerate: true }
    });
    expect(screen.getByRole('button', { name: 'Regenerate' })).toBeInTheDocument();
  });

  it('regenerates with the same model, or with another one from the menu (keyboard)', async () => {
    const regenerate = vi.spyOn(chats, 'regenerate').mockResolvedValue(true);
    const user = userEvent.setup();
    render(Host, {
      component: MessageItem,
      childProps: { message: answer(), canRegenerate: true }
    });
    await user.click(screen.getByRole('button', { name: 'Regenerate' }));
    expect(regenerate).toHaveBeenLastCalledWith('m1');

    screen.getByRole('button', { name: 'Regenerate with another model' }).focus();
    await user.keyboard('{Enter}');
    const items = await screen.findAllByRole('menuitem', { hidden: true });
    // The current model is not offered again.
    expect(items.map((i) => i.textContent?.trim())).toEqual(['Beta · Q4_K_M', 'Think · Q4_K_M']);
    await user.keyboard('{Enter}');
    await waitFor(() => expect(regenerate).toHaveBeenLastCalledWith('m1', 'b/Beta:Q4_K_M'));
  });

  it('marks the active in-chat search match', async () => {
    chats.current = {
      chat: {
        id: 'c1',
        title: 'x',
        modelId: null,
        providerId: null,
        optionsOverride: null,
        createdAt: 1,
        updatedAt: 1,
        contextFolder: null
      },
      messages: [answer()],
      options: { preset: 'balanced', options: {} as never }
    };
    search.open = true;
    search.query = 'hello';
    render(Host, { component: MessageItem, childProps: { message: answer() } });
    expect(screen.getByRole('article')).toHaveAttribute('aria-current', 'location');
  });
});

describe('RuntimeBanner', () => {
  it('explains a crash and reloads the model', async () => {
    runtime.state = {
      kind: 'error',
      modelId: 'a/Alpha:Q4_K_M',
      error: { code: 'OutOfMemory', message: 'oom', details: 'last stderr lines' }
    };
    const load = vi.spyOn(runtime, 'load').mockResolvedValue(true);
    const user = userEvent.setup();
    render(Host, {
      component: RuntimeBanner,
      childProps: { modelId: 'a/Alpha:Q4_K_M', modelName: 'Alpha' }
    });
    expect(screen.getByRole('alert')).toHaveTextContent('Alpha stopped');
    expect(screen.getByRole('alert')).toHaveTextContent('Not enough memory');
    await user.click(screen.getByRole('button', { name: 'Details' }));
    expect(screen.getByText('last stderr lines')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Reload Alpha' }));
    expect(load).toHaveBeenCalledWith('a/Alpha:Q4_K_M');
    runtime.state = { kind: 'idle' };
  });

  it('renders nothing while the runtime is healthy', () => {
    runtime.state = { kind: 'idle' };
    render(Host, {
      component: RuntimeBanner,
      childProps: { modelId: 'a/Alpha:Q4_K_M', modelName: 'Alpha' }
    });
    expect(screen.queryByRole('alert')).toBeNull();
  });
});

describe('FindBar', () => {
  it('reports the position and steps through matches', async () => {
    const user = userEvent.setup();
    chats.current = {
      chat: {
        id: 'c1',
        title: 'x',
        modelId: null,
        providerId: null,
        optionsOverride: null,
        createdAt: 1,
        updatedAt: 1,
        contextFolder: null
      },
      messages: [
        answer({ id: 'u1', role: 'user', content: 'find me' }),
        answer({ id: 'a1', content: 'I found me here' })
      ],
      options: { preset: 'balanced', options: {} as never }
    };
    search.open = true;
    search.query = 'me';
    search.active = 0;
    render(Host, { component: FindBar });
    expect(screen.getByRole('status')).toHaveTextContent('1 of 2');
    await user.click(screen.getByRole('button', { name: 'Next match' }));
    expect(screen.getByRole('status')).toHaveTextContent('2 of 2');
    await user.click(screen.getByRole('button', { name: 'Previous match' }));
    expect(screen.getByRole('status')).toHaveTextContent('1 of 2');
    search.query = 'zzz';
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('No matches'));
    expect(screen.getByRole('button', { name: 'Next match' })).toBeDisabled();
    await user.click(screen.getByRole('button', { name: 'Close search' }));
    expect(search.open).toBe(false);
  });
});

describe('ChatView scrolling', () => {
  function showChat(id: string) {
    chats.current = {
      chat: {
        id,
        title: id,
        modelId: null,
        providerId: null,
        optionsOverride: null,
        createdAt: 1,
        updatedAt: 1,
        contextFolder: null
      },
      messages: [answer({ id: `${id}-message`, chatId: id, role: 'user' })],
      options: { preset: 'balanced', options: {} as never }
    };
  }

  it('opens at the bottom, follows layout growth, and respects reading position until switching chats', async () => {
    let height = 1000;
    let scrollTop = 0;
    const heightSpy = vi
      .spyOn(Element.prototype, 'scrollHeight', 'get')
      .mockImplementation(() => height);
    const viewportSpy = vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(200);
    const scrollTopSetter = vi
      .spyOn(Element.prototype, 'scrollTop', 'set')
      .mockImplementation((value) => {
        scrollTop = Math.min(value, height - 200);
      });
    const scrollTopGetter = vi
      .spyOn(Element.prototype, 'scrollTop', 'get')
      .mockImplementation(() => scrollTop);
    let resize = () => {};
    const disconnect = vi.fn();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(callback: () => void) {
          resize = callback;
        }
        observe() {}
        disconnect = disconnect;
      }
    );

    try {
      showChat('first');
      const { unmount } = render(Host, { component: ChatView });
      const scroller = screen.getByRole('log').parentElement!.parentElement!;
      expect(scroller.scrollTop).toBe(800);

      height = 1400;
      resize();
      expect(scroller.scrollTop).toBe(1200);

      scroller.scrollTop = 400;
      await fireEvent.scroll(scroller);
      height = 1600;
      resize();
      expect(scroller.scrollTop).toBe(400);
      expect(screen.getByRole('button', { name: 'Jump to latest' })).toBeVisible();

      showChat('second');
      await tick();
      expect(scroller.scrollTop).toBe(1400);
      await waitFor(() =>
        expect(screen.queryByRole('button', { name: 'Jump to latest' })).toBeNull()
      );

      unmount();
      expect(disconnect).toHaveBeenCalledTimes(2);
    } finally {
      vi.unstubAllGlobals();
      heightSpy.mockRestore();
      viewportSpy.mockRestore();
      scrollTopSetter.mockRestore();
      scrollTopGetter.mockRestore();
    }
  });

  it('reveals a pending search result when its chat opens', () => {
    const reveal = vi.fn();
    const descriptor = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollIntoView');
    Object.defineProperty(Element.prototype, 'scrollIntoView', {
      value: reveal,
      configurable: true
    });
    const observe = vi.fn();
    const disconnect = vi.fn();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = observe;
        disconnect = disconnect;
      }
    );
    vi.stubGlobal('CSS', { escape: (value: string) => value });
    try {
      showChat('result');
      search.open = true;
      search.query = 'hello';
      search.pendingMessageId = 'result-message';
      const { unmount } = render(Host, { component: ChatView });

      const target = screen.getByText('Hello there').closest('[data-message-id]');
      expect(target).toHaveAttribute('data-message-id', 'result-message');
      expect(reveal.mock.contexts[0]).toBe(target);
      expect(reveal).toHaveBeenCalledWith(expect.objectContaining({ block: 'center' }));
      expect(search.pendingMessageId).toBeNull();
      expect(screen.getByRole('button', { name: 'Jump to latest' })).toBeVisible();
      unmount();
    } finally {
      if (descriptor) Object.defineProperty(Element.prototype, 'scrollIntoView', descriptor);
      else Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
      vi.unstubAllGlobals();
    }
  });
});

describe('Sidebar search', () => {
  it('opens on request, searches, and closes with Escape', async () => {
    const user = userEvent.setup();
    render(Host, { component: SidebarSearch });
    await user.click(screen.getByRole('button', { name: /Search Chats/ }));
    const field = await screen.findByRole('searchbox', { name: 'Search chats' });
    await waitFor(() => expect(field).toHaveFocus());
    await user.type(field, 'q');
    expect(search.query).toBe('q');
    await user.keyboard('{Escape}');
    expect(search.open).toBe(false);
    expect(screen.getByRole('button', { name: /Search Chats/ })).toBeInTheDocument();
  });

  it('lists results grouped by titles and messages, or an empty state', async () => {
    render(Host, { component: SearchResults });
    search.query = 'zebra';
    search.results = [];
    search.busy = false;
    expect(await screen.findByText(/No chat matches/)).toBeInTheDocument();
    search.results = [
      { chatId: 'c1', title: 'Zebra facts', messageId: null, snippet: 'Zebra facts', updatedAt: 1 },
      { chatId: 'c1', title: 'Zebra facts', messageId: 'm9', snippet: 'a zebra runs', updatedAt: 1 }
    ];
    expect(await screen.findByText('Titles')).toBeInTheDocument();
    expect(screen.getByText('Messages')).toBeInTheDocument();
    expect(screen.getAllByRole('button')).toHaveLength(2);
    search.results = [];
    search.query = '';
  });
});

describe('Thinking toggle', () => {
  async function chatWith(modelId: string) {
    const id = (await chats.create(modelId))!;
    await chats.open(id);
  }

  it('shows in the picker only for models that support it and updates the chat options', async () => {
    const user = userEvent.setup();
    await chatWith('t/Think:Q4_K_M');
    render(Host, {
      component: ModelPicker,
      childProps: { modelId: 't/Think:Q4_K_M', onselect: vi.fn() }
    });
    ui.modelPickerOpen = true;
    const toggle = await screen.findByRole('switch', { name: 'Thinking' });
    expect(toggle).toBeChecked();
    await user.click(toggle);
    await waitFor(() => expect(chats.options?.options.thinking).toBe(false));
  });

  it('is hidden for a model without a thinking switch', async () => {
    await chatWith('a/Alpha:Q4_K_M');
    render(Host, {
      component: ModelPicker,
      childProps: { modelId: 'a/Alpha:Q4_K_M', onselect: vi.fn() }
    });
    ui.modelPickerOpen = true;
    await screen.findByRole('combobox', { name: 'Search models' });
    expect(screen.queryByRole('switch', { name: 'Thinking' })).toBeNull();
  });
});

describe('ModelOptions (M6)', () => {
  async function setup(modelId = 'a/Alpha:Q4_K_M') {
    const id = (await chats.create(modelId))!;
    await chats.open(id);
    await runtime.init();
    await runtime.load(modelId);
    const onclose = vi.fn();
    render(Host, { component: ModelOptions, childProps: { onclose } });
    return { onclose, user: userEvent.setup() };
  }

  it('is a non-modal dialog that takes focus and closes with Escape', async () => {
    const { onclose, user } = await setup();
    const dialog = screen.getByRole('dialog', { name: 'Model options' });
    await waitFor(() => expect(dialog).toContainElement(document.activeElement as HTMLElement));
    await user.keyboard('{Escape}');
    expect(onclose).toHaveBeenCalled();
  });

  it('can set and clear the seed', async () => {
    const { user } = await setup();
    await user.click(screen.getByRole('button', { name: 'Sampling' }));
    const seed = screen.getByRole('spinbutton', { name: 'Seed' });
    await user.type(seed, '42');
    await user.tab();
    await waitFor(() => expect(chats.options?.options.seed).toBe(42));
    await user.click(await screen.findByRole('button', { name: 'Clear Seed' }));
    await waitFor(() => expect(chats.options?.options.seed).toBeNull());
  });

  it('shows the thinking switch only for models that support it', async () => {
    await setup('t/Think:Q4_K_M');
    expect(screen.getByRole('switch', { name: 'Thinking' })).toBeInTheDocument();
  });

  it('saves the current values as the default for this model', async () => {
    const { user } = await setup();
    await chats.setOptions({ temperature: 0.2 });
    await user.click(screen.getByRole('button', { name: 'Save as Default for This Model' }));
    await waitFor(() =>
      expect(ui.toasts.at(-1)?.message).toMatch(/Saved as the default for Alpha/)
    );
  });
});

describe('Engine settings', () => {
  it('edits threads, batch size and GPU layers', async () => {
    const user = userEvent.setup();
    render(Host, { component: EngineSection });
    const threads = screen.getByRole('spinbutton', { name: 'Threads' });
    await user.type(threads, '6');
    await user.tab();
    await waitFor(() => expect(settings.value.engine.threads).toBe(6));
    await user.clear(threads);
    await user.tab();
    await waitFor(() => expect(settings.value.engine.threads).toBe('auto'));
    await user.type(screen.getByRole('spinbutton', { name: 'Batch size' }), '512');
    await user.tab();
    await waitFor(() => expect(settings.value.engine.batchSize).toBe(512));
    const gpuLayers = within(screen.getByRole('radiogroup', { name: 'GPU layers' }));
    await user.click(gpuLayers.getByRole('radio', { name: 'All' }));
    await waitFor(() => expect(settings.value.engine.gpuLayers).toBe('all'));
    await user.click(gpuLayers.getByRole('radio', { name: 'Custom' }));
    await waitFor(() => expect(settings.value.engine.gpuLayers).toBe(99));
    await user.click(gpuLayers.getByRole('radio', { name: 'Auto' }));
    await waitFor(() => expect(settings.value.engine.gpuLayers).toBe('auto'));
    await user.click(screen.getByRole('radio', { name: 'On' }));
    await waitFor(() => expect(settings.value.engine.flashAttention).toBe('on'));
  });

  it('keeps the previous GPU layer count when the field is cleared', async () => {
    const user = userEvent.setup();
    await settings.update({ engine: { gpuLayers: 20 } });
    render(Host, { component: EngineSection });
    const field = screen.getByRole('spinbutton', { name: 'Layers' });
    await user.clear(field);
    await user.tab();
    expect(settings.value.engine.gpuLayers).toBe(20);
    expect(field).toHaveValue(20);
    await user.clear(field);
    await user.type(field, '0');
    await user.tab();
    await waitFor(() => expect(settings.value.engine.gpuLayers).toBe(0));
  });
});
