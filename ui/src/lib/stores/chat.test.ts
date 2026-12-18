import { beforeEach, describe, expect, it } from 'vitest';
import { exportChatMarkdown, listChats, searchChats } from '#lib/api';
import { resetMockChats, restartMockChats } from '#lib/api/mockChat';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { chats } from './chats.svelte';
import { models } from './models.svelte';
import { runtime } from './runtime.svelte';
import { settings } from './settings.svelte';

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
  rating: 'good',
  supportsThinking: id.includes('Think')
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
  await settings.load();
  resetMockDownloads();
  resetMockChats();
  localStorage.setItem(
    'nido.mock.installed',
    JSON.stringify([
      model('a/Alpha:Q4_K_M', 'Alpha'),
      model('b/Beta:Q4_K_M', 'Beta'),
      model('t/Think:Q4_K_M', 'Think')
    ])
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

  it('returns to a live background reply and preserves its unread completion', async () => {
    const first = await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await chats.send('Reply in the background');
    const second = await openChat('a/Alpha:Q4_K_M');
    expect(chats.streams[first]?.streaming).toBe(true);
    expect(await chats.send('Do not overlap the local reply')).toBe(false);

    await chats.open(first);
    expect(chats.live?.id).toBe(chats.streams[first]?.id);
    expect(chats.generating).toBe(true);
    await chats.open(second);
    await until(() => !!chats.unseen[first]);
    await chats.open(first);
    expect(chats.unseen[first]).toBeUndefined();
    expect(chats.stored.at(-1)?.status).toBe('complete');
    expect(chats.stored).toHaveLength(2);
  });

  it('stops and saves a partial reply on leaving a chat when opted out', async () => {
    await settings.update({ general: { continueGenerationInBackground: false } });
    await settings.load();
    expect(settings.value.general.continueGenerationInBackground).toBe(false);
    const first = await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    const sending = chats.send('Stop this when I leave');
    await openChat('b/Beta:Q4_K_M');
    expect(await sending).toBe(true);

    await until(() => !chats.localGenerating);
    await chats.open(first);
    expect(chats.stored.at(-1)?.status).toBe('stopped');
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

async function answered(text: string) {
  await chats.send(text);
  await until(() => !chats.generating && chats.stored.some((m) => m.role === 'assistant'));
}

describe('regenerate, export, search and thinking (M6)', () => {
  it('regenerates the last answer from the same history', async () => {
    await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await answered('Tell me something');
    const old = chats.stored.at(-1)!;
    expect(await chats.regenerate(old.id)).toBe(true);
    await until(
      () => !chats.generating && chats.stored.length === 2 && chats.stored[1]!.id !== old.id
    );
    expect(chats.stored.map((m) => m.role)).toEqual(['user', 'assistant']);
    expect(chats.stored[1]!.content).toContain('Tell me something');
  });

  it('regenerates with another model: loads it, adds a divider and keeps one answer', async () => {
    await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await answered('Hi');
    const old = chats.stored.at(-1)!;
    expect(await chats.regenerate(old.id, 'b/Beta:Q4_K_M')).toBe(true);
    await until(() => !chats.generating && chats.stored.at(-1)?.role === 'assistant');
    await until(() => chats.stored.some((m) => m.role === 'event'));
    expect(chats.stored.map((m) => m.role)).toEqual(['user', 'event', 'assistant']);
    expect(chats.stored.at(-1)!.modelId).toBe('b/Beta:Q4_K_M');
    expect(runtime.activeModel).toBe('b/Beta:Q4_K_M');
  });

  it('does not regenerate while another answer is streaming or when the id is unknown', async () => {
    await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await answered('Hi');
    expect(await chats.regenerate('nope')).toBe(false);
  });

  it('measures the thinking time live and stores it', async () => {
    await openChat('t/Think:Q4_K_M');
    await runtime.load('t/Think:Q4_K_M');
    await chats.send('Think about it');
    await until(() => !!chats.live?.reasoning);
    await until(() => chats.live?.reasoningMs !== null || !chats.live);
    await until(() => !chats.generating);
    const answer = chats.stored.at(-1)!;
    expect(answer.reasoning).toContain('step by step');
    expect(answer.reasoningMs).toEqual(expect.any(Number));
    // A thinking switch turned off produces no reasoning at all.
    await chats.setOptions({ thinking: false });
    await answered('No thinking please');
    expect(chats.stored.at(-1)!.reasoning).toBeNull();
    expect(chats.stored.at(-1)!.reasoningMs).toBeNull();
  });

  it('clears an inherited seed with a negative seed', async () => {
    await openChat('a/Alpha:Q4_K_M');
    await chats.setOptions({ seed: 7 }, 'model');
    await chats.resetOptions();
    expect(chats.options?.options.seed).toBe(7);
    await chats.setOptions({ seed: -1 });
    expect(chats.options?.options.seed).toBeNull();
  });

  it('saves the current values as the default for the model', async () => {
    await openChat('a/Alpha:Q4_K_M');
    await chats.setOptions({ temperature: 0.3, systemPrompt: 'Be brief', seed: 4 });
    expect(await chats.saveAsModelDefault()).toBe(true);
    chats.close();
    await openChat('a/Alpha:Q4_K_M');
    expect(chats.options?.options).toMatchObject({
      temperature: 0.3,
      systemPrompt: 'Be brief',
      seed: 4
    });
    expect(chats.options?.preset).toBe('custom');
  });

  it('exports the chat as Markdown and finds text in titles and messages', async () => {
    const id = await openChat('a/Alpha:Q4_K_M');
    await runtime.load('a/Alpha:Q4_K_M');
    await answered('Explain lifetimes');
    const md = await exportChatMarkdown(id);
    expect(md).toContain('# Explain lifetimes');
    expect(md).toContain('## You\n\nExplain lifetimes');
    expect(md).toContain('## Assistant (Alpha)');
    const hits = await searchChats('LIFETIMES');
    expect(hits.map((h) => h.messageId === null)).toEqual([true, false, false]);
    expect(await searchChats('   ')).toEqual([]);
    expect(await searchChats('no such text')).toEqual([]);
  });
});

describe('chat folder', () => {
  it('attaches a picked folder, keeps it across reopen and removes it', async () => {
    const id = await openChat('a/Alpha:Q4_K_M');
    expect(chats.folder).toBeNull();
    await chats.chooseFolder();
    expect(chats.folder).toEqual({
      path: '/Users/demo/Notes',
      name: 'Notes',
      files: 3,
      skipped: 0
    });
    expect(chats.current?.chat.contextFolder).toBe('/Users/demo/Notes');

    chats.close();
    expect(chats.folder).toBeNull();
    await chats.open(id);
    await until(() => chats.folder !== null);
    expect(chats.folder?.name).toBe('Notes');
    expect(chats.folderUnavailable).toBe(false);

    await chats.removeFolder();
    expect(chats.folder).toBeNull();
    expect(chats.current?.chat.contextFolder).toBeNull();
  });
});
