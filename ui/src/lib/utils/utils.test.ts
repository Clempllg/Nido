import { describe, expect, it, vi } from 'vitest';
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
    expect(matches(key({ key: 'n', metaKey: true }), { key: 'n', meta: true }, true)).toBe(true);
    expect(
      matches(key({ key: 'n', metaKey: true, shiftKey: true }), { key: 'n', meta: true }, true)
    ).toBe(false);
  });

  it('finds the SPEC 6.11 shortcuts', () => {
    expect(findShortcut(key({ key: 'n', metaKey: true }), false, true)).toBe('newChat');
    expect(findShortcut(key({ key: 'M', metaKey: true, shiftKey: true }), false, true)).toBe(
      'marketplace'
    );
    expect(findShortcut(key({ key: ',', metaKey: true }), false, true)).toBe('settings');
    expect(findShortcut(key({ key: '/', metaKey: true }), false, true)).toBe('modelPicker');
    expect(findShortcut(key({ key: 's', metaKey: true, ctrlKey: true }), false, true)).toBe(
      'toggleSidebar'
    );
    expect(findShortcut(key({ key: '.', metaKey: true }), false, true)).toBe('stopGeneration');
    expect(findShortcut(key({ key: 'Escape' }), false, true)).toBe('stopGeneration');
    expect(
      findShortcut(key({ key: 'Backspace', metaKey: true, shiftKey: true }), false, true)
    ).toBe('deleteChat');
    expect(findShortcut(key({ key: 'f', metaKey: true }), false, true)).toBe('find');
    // Inside Tauri the native menu owns Cmd+F too.
    expect(findShortcut(key({ key: 'f', metaKey: true }), true, true)).toBeNull();
  });

  it('leaves menu-owned shortcuts to the native menu inside Tauri', () => {
    expect(findShortcut(key({ key: 'n', metaKey: true }), true, true)).toBeNull();
    expect(findShortcut(key({ key: '/', metaKey: true }), true, true)).toBeNull();
    expect(findShortcut(key({ key: '.', metaKey: true }), true, true)).toBeNull();
    expect(
      findShortcut(key({ key: 'Backspace', metaKey: true, shiftKey: true }), true, true)
    ).toBeNull();
  });

  it('keeps Esc for stopping generation inside Tauri', () => {
    expect(findShortcut(key({ key: 'Escape' }), true, true)).toBe('stopGeneration');
  });

  it('uses Ctrl on Windows', () => {
    expect(findShortcut(key({ key: 'n', ctrlKey: true }), false, false)).toBe('newChat');
    expect(findShortcut(key({ key: 's', ctrlKey: true }), false, false)).toBe('toggleSidebar');
    expect(findShortcut(key({ key: 'n', metaKey: true }), false, false)).toBeNull();
    expect(findShortcut(key({ key: 'n', ctrlKey: true }), true, false)).toBeNull();
    expect(formatShortcut(shortcuts.marketplace[0], false)).toBe('Ctrl+Shift+M');
    expect(formatShortcut(shortcuts.toggleSidebar[0], false)).toBe('Ctrl+S');
    expect(formatShortcut(shortcuts.deleteChat[0], false)).toBe('Ctrl+Shift+Backspace');
  });

  it.each([
    { platform: 'MacIntel', modifiers: { metaKey: true }, label: '⌘N' },
    { platform: 'Win32', modifiers: { ctrlKey: true }, label: 'Ctrl+N' }
  ])('uses the detected $platform shortcuts by default', ({ platform, modifiers, label }) => {
    const detected = vi.spyOn(navigator, 'platform', 'get').mockReturnValue(platform);
    try {
      expect(findShortcut(key({ key: 'n', ...modifiers }), false)).toBe('newChat');
      expect(formatShortcut(shortcuts.newChat[0])).toBe(label);
    } finally {
      detected.mockRestore();
    }
  });

  it('formats glyphs', () => {
    expect(formatShortcut(shortcuts.marketplace[0], true)).toBe('⇧⌘M');
    expect(formatShortcut(shortcuts.toggleSidebar[0], true)).toBe('⌃⌘S');
    expect(formatShortcut(shortcuts.settings[0], true)).toBe('⌘,');
  });
});

describe('download formatters', () => {
  it('formats rate, duration and percent', async () => {
    const f = await import('./format');
    expect(f.formatRate(12.34 * 1024 ** 2)).toBe('12.3 MB/s');
    expect(f.formatRate(512 * 1024)).toBe('512 KB/s');
    expect(f.formatDuration(45)).toBe('45s');
    expect(f.formatDuration(200)).toBe('3m 20s');
    expect(f.formatDuration(3900)).toBe('1h 5m');
    expect(f.formatDuration(null)).toBeNull();
    expect(f.remainingSeconds(50, 150, 10)).toBe(10);
    expect(f.remainingSeconds(50, 150, 0)).toBeNull();
    expect(f.percent(1, 4)).toBe(25);
    expect(f.formatRelativeTime(null)).toBeNull();
    expect(f.formatRelativeTime(0, 3 * 86_400_000)).toBe('3 days ago');
  });
});
