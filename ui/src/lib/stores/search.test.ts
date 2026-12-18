import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { resetMockChats } from '#lib/api/mockChat';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { chats } from './chats.svelte';
import { models } from './models.svelte';
import { runtime } from './runtime.svelte';
import { SEARCH_DEBOUNCE_MS, search } from './search.svelte';

const model = {
  id: 'a/Alpha:Q4_K_M',
  repoId: 'a/Alpha',
  quant: 'Q4_K_M',
  displayName: 'Alpha',
  files: [{ path: '/m/a.gguf', size: 100, sha256: null }],
  totalBytes: 100,
  architecture: 'llama',
  sizeLabel: '1B',
  contextLength: 32768,
  available: true,
  installedAt: 1,
  lastUsedAt: null,
  rating: 'good',
  supportsThinking: false
};

async function until(check: () => boolean, ms = 2000) {
  const start = Date.now();
  while (!check()) {
    if (Date.now() - start > ms) throw new Error('timed out');
    await new Promise((r) => setTimeout(r, 5));
  }
}

async function chatWith(text: string) {
  const id = (await chats.create('a/Alpha:Q4_K_M'))!;
  await chats.open(id);
  await chats.send(text);
  await until(() => !chats.generating && chats.stored.length === 2);
  return id;
}

beforeEach(async () => {
  localStorage.clear();
  resetMockDownloads();
  resetMockChats();
  localStorage.setItem('nido.mock.installed', JSON.stringify([model]));
  await models.refresh();
  chats.close();
  runtime.dispose();
  await runtime.init();
  await runtime.load(model.id);
  search.close();
});

afterEach(() => {
  vi.useRealTimers();
});

describe('chat search store', () => {
  it('searches titles and messages after a debounce, titles first', async () => {
    await chatWith('Explain closures');
    search.show();
    search.setQuery('closures');
    expect(search.busy).toBe(true);
    await new Promise((r) => setTimeout(r, SEARCH_DEBOUNCE_MS + 50));
    await until(() => !search.busy);
    expect(search.titleHits).toHaveLength(1);
    expect(search.messageHits.length).toBeGreaterThan(0);
    expect(search.results[0]!.messageId).toBeNull();
  });

  it('clears results for an empty query and on close', async () => {
    await chatWith('Explain closures');
    search.show();
    search.setQuery('closures');
    await search.run();
    expect(search.results.length).toBeGreaterThan(0);
    search.setQuery('  ');
    expect(search.results).toEqual([]);
    search.setQuery('closures');
    await search.run();
    search.close();
    expect(search).toMatchObject({ open: false, query: '', results: [] });
  });

  it('steps through the matches of the open chat and wraps around', async () => {
    await chatWith('Explain closures');
    search.show();
    search.setQuery('closures');
    // The user message and the canned answer (which repeats the prompt) both match.
    expect(search.matches).toHaveLength(2);
    expect(search.activeMessageId).toBe(search.matches[0]!.messageId);
    search.next();
    expect(search.active).toBe(1);
    search.next();
    expect(search.active).toBe(0);
    search.previous();
    expect(search.active).toBe(1);
    search.focusMessage(search.matches[0]!.messageId);
    expect(search.active).toBe(0);
  });

  it('has no in-chat matches while closed or without a query', async () => {
    await chatWith('Explain closures');
    expect(search.matches).toEqual([]);
    search.show();
    expect(search.matches).toEqual([]);
  });
});
