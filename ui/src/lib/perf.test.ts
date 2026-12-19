import { render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ChatSummary, ModelSummary } from '#lib/api';
import { parseAnswer, renderCacheSize } from '#lib/markdown/chat';
import { chats, type UiMessage } from '#lib/stores/chats.svelte';
import Host from '#lib/testing/TestHost.svelte';
import MessageList from './components/chat/MessageList.svelte';
import Sidebar from './components/layout/Sidebar.svelte';
import ModelGrid from './components/marketplace/ModelGrid.svelte';

const parse = vi.hoisted(() => ({ calls: [] as string[] }));
vi.mock('#lib/markdown/chat', async (original) => {
  const real = await original<typeof import('#lib/markdown/chat')>();
  return {
    ...real,
    parseAnswer: (source: string) => {
      parse.calls.push(source);
      return real.parseAnswer(source);
    }
  };
});

/**
 * Performance budgets for long chats and large lists (SPEC 11, M6 performance pass). Budgets
 * are generous (CI machines vary); the point is to fail on an accidental O(n) render per token
 * or per row, not to benchmark.
 */
// Shared CI runners are slower than developer machines, particularly Windows with jsdom.
const ciBudgetScale = process.platform === 'win32' ? 6 : 4;
const budget = (ms: number) => ms * (process.env.CI ? ciBudgetScale : 1);
// The default 5 s test timeout must stretch with the budgets.
vi.setConfig({ testTimeout: budget(10_000) });
const message = (i: number, over: Partial<UiMessage> = {}): UiMessage => ({
  id: `m${i}`,
  chatId: 'c',
  role: i % 2 === 0 ? 'user' : 'assistant',
  content:
    i % 2 === 0
      ? `Question number ${i}`
      : `Answer ${i}: **bold** text with a list\n\n- one\n- two\n\n\`\`\`ts\nconst n = ${i};\n\`\`\`\n`,
  reasoning: null,
  modelId: 'a/Alpha:Q4_K_M',
  optionsSnapshot: null,
  tokensPerSecond: null,
  tokenCount: null,
  promptTokenCount: null,
  generatedTokenCount: null,
  status: 'complete',
  createdAt: i,
  reasoningMs: null,
  ...over
});

class NeverVisible {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}

beforeEach(() => {
  parse.calls.length = 0;
  // Nothing is near the viewport: lazily rendered answers stay unparsed.
  vi.stubGlobal('IntersectionObserver', NeverVisible);
});

afterEach(() => {
  vi.unstubAllGlobals();
  chats.close();
  chats.items = [];
  chats.streams = {};
});

describe('long chat', () => {
  it('renders 1500 stored messages without parsing the off-screen answers', () => {
    const messages = Array.from({ length: 1500 }, (_, i) => message(i));
    const start = performance.now();
    render(Host, { component: MessageList, childProps: { messages } });
    const elapsed = performance.now() - start;
    expect(screen.getAllByRole('article')).toHaveLength(750);
    expect(parse.calls).toHaveLength(0);
    expect(elapsed, `rendered in ${Math.round(elapsed)} ms`).toBeLessThan(budget(4000));
    // Assistive technology still reads the plain text of lazily rendered answers.
    expect(screen.getByText(/Answer 1499: \*\*bold\*\*/)).toBeInTheDocument();
  });

  it('streaming only re-renders the live answer, not the stored ones', async () => {
    const stored = Array.from({ length: 400 }, (_, i) => message(i));
    const live: UiMessage = message(9999, { content: '', streaming: true, id: 'live' });
    chats.current = {
      chat: {
        id: 'c',
        title: 't',
        modelId: null,
        providerId: null,
        optionsOverride: null,
        createdAt: 1,
        updatedAt: 1,
        contextFolder: null
      },
      messages: stored,
      options: { preset: 'balanced', options: {} as never }
    };
    chats.streams = { c: live };
    render(Host, {
      component: MessageList,
      childProps: { messages: chats.stored, live: chats.live }
    });
    parse.calls.length = 0;
    const start = performance.now();
    for (let i = 0; i < 300; i++) {
      chats.streams.c!.content += `token${i} `;
      if (i % 20 === 0) await tick();
    }
    await new Promise((r) => setTimeout(r, 60));
    const elapsed = performance.now() - start;
    // Every parse during streaming belongs to the live answer.
    expect(parse.calls.every((s) => s.startsWith('token0 '))).toBe(true);
    expect(elapsed, `300 tokens in ${Math.round(elapsed)} ms`).toBeLessThan(budget(2000));
    expect(chats.stored).toHaveLength(400);
  });

  it('re-renders at most once per frame while a long answer streams in', async () => {
    const live: UiMessage = message(1, { content: 'x', streaming: true, id: 'live' });
    chats.current = {
      chat: {
        id: 'c',
        title: 't',
        modelId: null,
        providerId: null,
        optionsOverride: null,
        createdAt: 1,
        updatedAt: 1,
        contextFolder: null
      },
      messages: [],
      options: { preset: 'balanced', options: {} as never }
    };
    chats.streams = { c: live };
    render(Host, { component: MessageList, childProps: { messages: [], live: chats.live } });
    parse.calls.length = 0;
    for (let i = 0; i < 500; i++) chats.streams.c!.content += 'word ';
    await new Promise((r) => setTimeout(r, 100));
    expect(parse.calls.length).toBeLessThan(20);
  });

  it('serves unchanged Markdown runs from the sanitized-HTML cache', () => {
    const source = 'Intro **text**\n\n```ts\nconst a = 1;\n```\n\nOutro';
    parseAnswer(source);
    const size = renderCacheSize();
    parseAnswer(source);
    parseAnswer(`${source} and more`);
    // The unchanged runs are cache hits; only the grown last run adds one entry.
    expect(renderCacheSize() - size).toBeLessThanOrEqual(1);
  });
});

describe('large lists', () => {
  it('renders a sidebar with 3000 chats, each row skippable by the browser', () => {
    const items: ChatSummary[] = Array.from({ length: 3000 }, (_, i) => ({
      id: `c${i}`,
      title: `Chat ${i}`,
      modelId: null,
      createdAt: Date.now() - i * 1000,
      updatedAt: Date.now() - i * 1000
    }));
    chats.items = items;
    chats.loaded = true;
    const start = performance.now();
    const { container } = render(Host, { component: Sidebar as never });
    const elapsed = performance.now() - start;
    expect(container.querySelectorAll('li.nido-row')).toHaveLength(3000);
    expect(elapsed, `sidebar in ${Math.round(elapsed)} ms`).toBeLessThan(budget(6000));
  });

  it('renders 600 model cards, each skippable by the browser', () => {
    const entries = Array.from({ length: 600 }, (_, i) => ({
      summary: {
        repoId: `org/model-${i}`,
        author: 'org',
        name: `model-${i}`,
        downloads: i,
        likes: 0,
        lastModified: '2026-01-01',
        tags: [],
        pipelineTag: null,
        gated: false,
        sizeLabel: '7B',
        sizeBillions: 7
      } satisfies ModelSummary,
      rating: undefined
    }));
    const start = performance.now();
    const { container } = render(Host, {
      component: ModelGrid as never,
      childProps: { entries, label: 'Models', onopen: () => {} }
    });
    const elapsed = performance.now() - start;
    expect(container.querySelectorAll('li.nido-card')).toHaveLength(600);
    expect(elapsed, `grid in ${Math.round(elapsed)} ms`).toBeLessThan(budget(6000));
  });
});
