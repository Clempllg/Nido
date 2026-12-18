import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ChatWithMessages } from '#lib/api';

const pending = new Map<string, (chat: ChatWithMessages) => void>();

vi.mock('#lib/api', async (original) => ({
  ...(await original<typeof import('#lib/api')>()),
  getChat: (id: string) => new Promise<ChatWithMessages>((resolve) => pending.set(id, resolve))
}));

import { chats } from './chats.svelte';

const fake = (id: string) => ({ chat: { id }, messages: [], options: null }) as never;

beforeEach(() => {
  pending.clear();
  chats.close();
});

describe('chats.open', () => {
  it('keeps the latest chat when an older load resolves last', async () => {
    const first = chats.open('a');
    const second = chats.open('b');
    pending.get('b')!(fake('b'));
    await second;
    pending.get('a')!(fake('a'));
    await first;
    expect(chats.currentId).toBe('b');
  });

  it('does not reopen a chat that was closed while it loaded', async () => {
    const opening = chats.open('a');
    chats.close();
    pending.get('a')!(fake('a'));
    await opening;
    expect(chats.current).toBeNull();
  });
});
