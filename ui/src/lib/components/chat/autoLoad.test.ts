import { render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { resetMockChats } from '#lib/api/mockChat';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { chats } from '#lib/stores/chats.svelte';
import { models } from '#lib/stores/models.svelte';
import { runtime } from '#lib/stores/runtime.svelte';
import Host from '#lib/testing/TestHost.svelte';
import ChatView from './ChatView.svelte';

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
  lastUsedAt: 1,
  rating: 'good'
});

beforeEach(async () => {
  localStorage.clear();
  resetMockDownloads();
  resetMockChats();
  chats.close();
  localStorage.setItem(
    'nido.mock.installed',
    JSON.stringify([installed('a/Alpha:Q4_K_M', 'Alpha'), installed('b/Beta:Q4_K_M', 'Beta')])
  );
  await models.refresh();
  await runtime.init();
});

describe('automatic model loading', () => {
  it('loads the chat model by itself and shows no Load button', async () => {
    const load = vi.spyOn(runtime, 'load');
    const id = (await chats.create('a/Alpha:Q4_K_M'))!;
    await chats.open(id);
    render(Host, { component: ChatView });
    await waitFor(() => expect(load).toHaveBeenCalledWith('a/Alpha:Q4_K_M'));
    expect(screen.queryByRole('button', { name: /^Load / })).toBeNull();
    load.mockRestore();
  });

  it('waits for the background answer before automatically loading a different model', async () => {
    const first = (await chats.create('a/Alpha:Q4_K_M'))!;
    await chats.open(first);
    await runtime.load('a/Alpha:Q4_K_M');
    await chats.send('Finish this reply');

    const load = vi.spyOn(runtime, 'load');
    const second = (await chats.create('b/Beta:Q4_K_M'))!;
    await chats.open(second);
    render(Host, { component: ChatView });
    expect(screen.getByText(/another chat is using the local model/i)).toBeInTheDocument();
    expect(load).not.toHaveBeenCalled();

    await waitFor(() => expect(load).toHaveBeenCalledWith('b/Beta:Q4_K_M'));
    await chats.open(first);
    expect(chats.stored.at(-1)?.status).toBe('complete');
    load.mockRestore();
  });

  it('does not load the same chat model a second time after a manual unload', async () => {
    const load = vi.spyOn(runtime, 'load');
    const id = (await chats.create('a/Alpha:Q4_K_M'))!;
    await chats.open(id);
    render(Host, { component: ChatView });
    await waitFor(() => expect(load).toHaveBeenCalledTimes(1));
    await runtime.unload();
    await new Promise((r) => setTimeout(r, 50));
    expect(load).toHaveBeenCalledTimes(1);
    load.mockRestore();
  });
});
