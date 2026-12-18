/** Keyboard shortcut helpers (SPEC 6.11). macOS only: Cmd is `metaKey`. */

export interface Shortcut {
  /** `KeyboardEvent.key` in lower case, or a named key such as `backspace` / `escape`. */
  key: string;
  meta?: boolean;
  shift?: boolean;
  ctrl?: boolean;
  alt?: boolean;
}

export type ShortcutId =
  | 'newChat'
  | 'marketplace'
  | 'settings'
  | 'modelPicker'
  | 'stopGeneration'
  | 'toggleSidebar'
  | 'deleteChat'
  | 'find';

export const shortcuts: Record<ShortcutId, Shortcut[]> = {
  newChat: [{ key: 'n', meta: true }],
  marketplace: [{ key: 'm', meta: true, shift: true }],
  settings: [{ key: ',', meta: true }],
  modelPicker: [{ key: '/', meta: true }],
  stopGeneration: [{ key: '.', meta: true }, { key: 'escape' }],
  toggleSidebar: [{ key: 's', meta: true, ctrl: true }],
  deleteChat: [{ key: 'backspace', meta: true, shift: true }],
  find: [{ key: 'f', meta: true }]
};

/** Shortcuts owned by the native menu: inside Tauri the menu fires them, so JS must not. */
export const menuOwned: ShortcutId[] = ['newChat', 'marketplace', 'settings', 'toggleSidebar'];

export function matches(event: KeyboardEvent, shortcut: Shortcut): boolean {
  return (
    event.key.toLowerCase() === shortcut.key &&
    event.metaKey === !!shortcut.meta &&
    event.shiftKey === !!shortcut.shift &&
    event.ctrlKey === !!shortcut.ctrl &&
    event.altKey === !!shortcut.alt
  );
}

/** Returns the id of the shortcut triggered by the event, if any. */
export function findShortcut(event: KeyboardEvent, native: boolean): ShortcutId | null {
  for (const [id, list] of Object.entries(shortcuts) as [ShortcutId, Shortcut[]][]) {
    if (native && menuOwned.includes(id)) continue;
    if (list.some((s) => matches(event, s))) return id;
  }
  return null;
}

const KEY_LABELS: Record<string, string> = {
  backspace: '⌫',
  escape: 'Esc',
  ',': ',',
  '.': '.',
  '/': '/'
};

/** Formats a shortcut as macOS glyphs, e.g. `⇧⌘M`. */
export function formatShortcut(shortcut: Shortcut): string {
  const key = KEY_LABELS[shortcut.key] ?? shortcut.key.toUpperCase();
  return `${shortcut.ctrl ? '⌃' : ''}${shortcut.alt ? '⌥' : ''}${shortcut.shift ? '⇧' : ''}${
    shortcut.meta ? '⌘' : ''
  }${key}`;
}
