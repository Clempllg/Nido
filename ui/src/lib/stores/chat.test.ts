import { beforeEach, describe, expect, it } from 'vitest';
import { listChats } from '#lib/api';
import { resetMockChats, restartMockChats } from '#lib/api/mockChat';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { chats } from './chats.svelte';
import { models } from './models.svelte';
import { runtime } from './runtime.svelte';

const model = (id: string, name: string, lastUsedAt: number | null = null) => ({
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
  lastUsedAt,
  rating: 'good'
});

async function until(check: () => boolean, ms = 2000) {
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
  localStorage.setItem(
    'nido.mock.installed',
    JSON.stringify([model('a/Alpha:Q4_K_M', 'Alpha'), model('b/Beta:Q4_K_M', 'Beta')])
  );
  await models.refresh();
  runtime.dispose();
  chats.close();
  chats.items = [];
  await runtime.init();
});

async function openChat(modelId?: string) {
  const id = (await chats.create(modelId))!;
  await chats.open(id);
  return id;
}

describe('runtime store', () => {
  it('follows loading then ready with an estimated progress', async () => {
    const pending = runtime.load('a/Alpha:Q4_K_M');
    await until(() => runtime.isLoading);
    expect(runtime.activeModel).toBe('a/Alpha:Q4_K_M');
    expect(runtime.progress).not.toBeNull();
    await pending;
    await until(() => runtime.isReady);
    expect(runtime.progress).toBeNull();
    expect(runtime.activeModelName).toBe('Alpha');
    expect(runtime.loadOptions?.contextLength).toBe(8192);
  });

  it('latest load wins and unload goes idle', async () => {
    const first = runtime.load('a/Alpha:Q4_K_M');
    const second = runtime.load('b/Beta:Q4_K_M');
    expect(await first).toBe(false); // superseded loads are silent
    expect(await second).toBe(true);
    expect(runtime.activeModel).toBe('b/Beta:Q4_K_M');
    await runtime.unload();
    expect(runtime.state.kind).toBe('idle');
  });
});

describe('chats store', () => {
  it('streams an answer, stores it and lists the chat', async () => {
    const id = await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    expect(await chats.send('Hello   there')).toBe(true);
    await until(() => chats.generating);
    await until(() => !chats.generating);
    expect(chats.messages.map((m) => m.role)).toEqual(['user', 'assistant']);
    const answer = chats.messages[1]!;
    expect(answer.content).toContain('```ts');
    expect(answer.status).toBe('complete');
    expect(answer.tokensPerSecond).toBe(42.5);
    await until(() => chats.items.length === 1);
    expect(chats.items[0]).toMatchObject({ id, title: 'Hello there' });
    expect(chats.groups[0]?.id).toBe('today');
  });

  it('stops generation and keeps the partial answer', async () => {
    await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await chats.send('long one');
    await until(() => (chats.messages.at(-1)?.content.length ?? 0) > 5);
    await chats.stop();
    await until(() => !chats.generating);
    const last = chats.messages.at(-1)!;
    expect(last.status).toBe('stopped');
    expect(last.content.length).toBeGreaterThan(0);
  });

  it('refuses to send when the chat model is not loaded', async () => {
    await openChat('a/Alpha:Q4_K_M');
    expect(await chats.send('hi')).toBe(false);
    expect(chats.messages.filter((m) => m.role === 'user')).toHaveLength(0);
  });

  it('switches model mid-chat with a divider and loads the new model', async () => {
    await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await chats.send('first');
    await until(() => !chats.generating && chats.messages.length === 2);
    await chats.selectModel('b/Beta:Q4_K_M');
    await until(() => runtime.isReady && runtime.activeModel === 'b/Beta:Q4_K_M');
    const divider = chats.messages.at(-1)!;
    expect(divider).toMatchObject({ role: 'event', content: 'Beta' });
    expect(chats.modelId).toBe('b/Beta:Q4_K_M');
  });

  it('applies presets and edits instantly, per chat or per model', async () => {
    await openChat('a/Alpha:Q4_K_M');
    expect(chats.options?.preset).toBe('balanced');
    await chats.setOptions({ preset: 'creative' });
    expect(chats.options).toMatchObject({ preset: 'creative', options: { topK: 100 } });
    await chats.setOptions({ temperature: 0.4 });
    expect(chats.options?.preset).toBe('custom');
    await chats.setOptions({ systemPrompt: 'Be terse' }, 'model');
    // Saved as the model default, so a second chat with that model inherits it.
    await chats.resetOptions();
    expect(chats.options?.options.systemPrompt).toBe('Be terse');
    chats.close();
    await openChat('a/Alpha:Q4_K_M');
    expect(chats.options?.options.systemPrompt).toBe('Be terse');
  });

  it('keeps conversations across a restart and prunes nothing that has messages', async () => {
    const id = await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await chats.send('remember me');
    await until(() => !chats.generating && chats.messages.length === 2);
    await openChat('b/Beta:Q4_K_M'); // an empty chat that is never used

    restartMockChats();
    chats.close();
    const list = await listChats();
    expect(list.map((c) => c.id)).toEqual([id]);
    await chats.open(id);
    expect(chats.messages.map((m) => m.content)[0]).toBe('remember me');
    expect(chats.messages).toHaveLength(2);
  });

  it('renames and deletes chats', async () => {
    const id = await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await chats.send('title me');
    await until(() => !chats.generating && chats.messages.length === 2);
    await chats.rename(id, '  Better title ');
    expect(chats.find(id)?.title).toBe('Better title');
    expect(await chats.remove(id)).toBe(true);
    expect(chats.items).toHaveLength(0);
    expect(chats.current).toBeNull();
  });

  it('opens an unknown chat as an error', async () => {
    expect(await chats.open('nope')).toBe(false);
    expect(chats.loadError?.code).toBe('NotFound');
  });
});
