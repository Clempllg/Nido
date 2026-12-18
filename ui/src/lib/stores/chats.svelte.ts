import { groupChats } from '#lib/utils/groupChats';
import { t, type MessageKey } from '#lib/i18n/t';

export interface ChatItem {
  id: string;
  title: string;
  updatedAt: number;
}

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

/** Placeholder conversations until chats are stored (milestone 0.5). */
function placeholderChats(now: number): ChatItem[] {
  const entries: [string, MessageKey, number][] = [
    ['placeholder-1', 'sidebar.placeholderChats.one', 2 * HOUR],
    ['placeholder-2', 'sidebar.placeholderChats.two', 5 * HOUR],
    ['placeholder-3', 'sidebar.placeholderChats.three', DAY + HOUR],
    ['placeholder-4', 'sidebar.placeholderChats.four', 4 * DAY],
    ['placeholder-5', 'sidebar.placeholderChats.five', 12 * DAY],
    ['placeholder-6', 'sidebar.placeholderChats.six', 60 * DAY]
  ];
  return entries.map(([id, key, ago]) => ({ id, title: t(key), updatedAt: now - ago }));
}

class ChatsStore {
  items = $state<ChatItem[]>(placeholderChats(Date.now()));
  groups = $derived(groupChats(this.items, Date.now()));

  find(id: string): ChatItem | undefined {
    return this.items.find((c) => c.id === id);
  }
}

export const chats = new ChatsStore();
