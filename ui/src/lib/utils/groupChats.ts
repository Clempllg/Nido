export type ChatGroupId = 'today' | 'yesterday' | 'previous7' | 'previous30' | 'older';

export interface DatedItem {
  updatedAt: number;
}

export const chatGroupOrder: ChatGroupId[] = [
  'today',
  'yesterday',
  'previous7',
  'previous30',
  'older'
];

const DAY = 86_400_000;

function startOfDay(ms: number): number {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** Bucket for a chat last updated at `updatedAt` (SPEC 6.4). */
export function chatGroupFor(updatedAt: number, now: number): ChatGroupId {
  const today = startOfDay(now);
  if (updatedAt >= today) return 'today';
  if (updatedAt >= today - DAY) return 'yesterday';
  if (updatedAt >= today - 7 * DAY) return 'previous7';
  if (updatedAt >= today - 30 * DAY) return 'previous30';
  return 'older';
}

/** Groups items (most recent first) by date bucket, omitting empty buckets. */
export function groupChats<T extends DatedItem>(
  items: T[],
  now: number
): { id: ChatGroupId; items: T[] }[] {
  const sorted = [...items].sort((a, b) => b.updatedAt - a.updatedAt);
  return chatGroupOrder
    .map((id) => ({ id, items: sorted.filter((c) => chatGroupFor(c.updatedAt, now) === id) }))
    .filter((g) => g.items.length > 0);
}
