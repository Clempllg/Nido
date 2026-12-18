import { describe, expect, it } from 'vitest';
import { cn } from './cn';
import { formatBytes, formatMemory } from './format';
import { chatGroupFor, groupChats } from './groupChats';
import { findShortcut, formatShortcut, matches, shortcuts } from './keyboard';

const key = (init: KeyboardEventInit & { key: string }) => new KeyboardEvent('keydown', init);

describe('cn', () => {
  it('joins and skips falsy values', () => {
    expect(cn('a', false, null, undefined, 'b', ['c', { d: true, e: false }])).toBe('a b c d');
  });
});

describe('format', () => {
  it('formats bytes', () => {
    expect(formatBytes(13.5 * 1024 ** 3)).toBe('13.5 GB');
    expect(formatBytes(512 * 1024 ** 2)).toBe('512 MB');
    expect(formatMemory(18 * 1024 ** 3)).toBe('18 GB');
  });
});

describe('groupChats', () => {
  const now = new Date(2026, 11, 18, 15, 0).getTime();
  const hours = (n: number) => now - n * 3_600_000;
  const days = (n: number) => now - n * 86_400_000;

  it('buckets by calendar day', () => {
    expect(chatGroupFor(hours(1), now)).toBe('today');
    expect(chatGroupFor(hours(20), now)).toBe('yesterday');
    expect(chatGroupFor(days(3), now)).toBe('previous7');
    expect(chatGroupFor(days(20), now)).toBe('previous30');
    expect(chatGroupFor(days(90), now)).toBe('older');
  });

  it('omits empty groups and sorts newest first', () => {
    const groups = groupChats(
      [
        { id: 'old', updatedAt: days(90) },
        { id: 'b', updatedAt: hours(2) },
        { id: 'a', updatedAt: hours(1) }
      ],
      now
    );
    expect(groups.map((g) => g.id)).toEqual(['today', 'older']);
    expect(groups[0].items.map((c) => c.id)).toEqual(['a', 'b']);
  });
});

describe('keyboard shortcuts', () => {
  it('matches modifiers exactly', () => {
    expect(matches(key({ key: 'n', metaKey: true }), { key: 'n', meta: true })).toBe(true);
    expect(
      matches(key({ key: 'n', metaKey: true, shiftKey: true }), { key: 'n', meta: true })
    ).toBe(false);
  });

  it('finds the SPEC 6.11 shortcuts', () => {
    expect(findShortcut(key({ key: 'n', metaKey: true }), false)).toBe('newChat');
    expect(findShortcut(key({ key: 'M', metaKey: true, shiftKey: true }), false)).toBe(
      'marketplace'
    );
    expect(findShortcut(key({ key: ',', metaKey: true }), false)).toBe('settings');
    expect(findShortcut(key({ key: '/', metaKey: true }), false)).toBe('modelPicker');
    expect(findShortcut(key({ key: 's', metaKey: true, ctrlKey: true }), false)).toBe(
      'toggleSidebar'
    );
    expect(findShortcut(key({ key: '.', metaKey: true }), false)).toBe('stopGeneration');
    expect(findShortcut(key({ key: 'Escape' }), false)).toBe('stopGeneration');
    expect(findShortcut(key({ key: 'Backspace', metaKey: true, shiftKey: true }), false)).toBe(
      'deleteChat'
    );
  });

  it('leaves menu-owned shortcuts to the native menu inside Tauri', () => {
    expect(findShortcut(key({ key: 'n', metaKey: true }), true)).toBeNull();
    expect(findShortcut(key({ key: '/', metaKey: true }), true)).toBe('modelPicker');
  });

  it('formats glyphs', () => {
    expect(formatShortcut(shortcuts.marketplace[0])).toBe('⇧⌘M');
    expect(formatShortcut(shortcuts.toggleSidebar[0])).toBe('⌃⌘S');
    expect(formatShortcut(shortcuts.settings[0])).toBe('⌘,');
  });
});
