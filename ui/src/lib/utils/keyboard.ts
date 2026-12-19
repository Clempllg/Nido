import { t } from '#lib/i18n/t';
import { isMacPlatform } from './platform';

/** Keyboard shortcut helpers (SPEC 6.11). */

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
  | 'find'
  | 'exportChat'
  | 'renameChat'
  | 'regenerate'
  | 'modelOptions'
  | 'unloadModel'
  | 'addFiles'
  | 'addFolder';

export const shortcuts: Record<ShortcutId, Shortcut[]> = {
  newChat: [{ key: 'n', meta: true }],
  marketplace: [{ key: 'm', meta: true, shift: true }],
  settings: [{ key: ',', meta: true }],
  modelPicker: [{ key: '/', meta: true }],
  stopGeneration: [{ key: '.', meta: true }, { key: 'escape' }],
  toggleSidebar: [{ key: 's', meta: true, ctrl: true }],
  deleteChat: [{ key: 'backspace', meta: true, shift: true }],
  find: [{ key: 'f', meta: true }],
  // Menu-only commands: no keyboard shortcut.
  exportChat: [],
  renameChat: [],
  regenerate: [],
  modelOptions: [],
  unloadModel: [],
  addFiles: [],
  addFolder: []
};

/**
 * Shortcuts owned by the native menu: inside Tauri the menu fires them, so JS must not. Keys
 * without a modifier (Esc) cannot be menu accelerators, so JS keeps handling those.
 */
export const menuOwned: ShortcutId[] = [
  'newChat',
  'marketplace',
  'settings',
  'toggleSidebar',
  'find',
  'deleteChat',
  'modelPicker',
  'stopGeneration'
];

/** True when the shortcut can be a native menu accelerator (it has a command modifier). */
function isAccelerator(shortcut: Shortcut): boolean {
  return !!(shortcut.meta || shortcut.ctrl || shortcut.alt);
}

export function matches(event: KeyboardEvent, shortcut: Shortcut, mac = isMacPlatform()): boolean {
  return (
    event.key.toLowerCase() === shortcut.key &&
    event.metaKey === (mac && !!shortcut.meta) &&
    event.shiftKey === !!shortcut.shift &&
    event.ctrlKey === (mac ? !!shortcut.ctrl : !!(shortcut.meta || shortcut.ctrl)) &&
    event.altKey === !!shortcut.alt
  );
}

/** Returns the id of the shortcut triggered by the event, if any. */
export function findShortcut(
  event: KeyboardEvent,
  native: boolean,
  mac = isMacPlatform()
): ShortcutId | null {
  for (const [id, list] of Object.entries(shortcuts) as [ShortcutId, Shortcut[]][]) {
    const owned = native && menuOwned.includes(id);
    if (list.some((s) => (!owned || !isAccelerator(s)) && matches(event, s, mac))) return id;
  }
  return null;
}

/** Formats a shortcut for the current platform, e.g. `⇧⌘M` or `Ctrl+Shift+M`. */
export function formatShortcut(shortcut: Shortcut, mac = isMacPlatform()): string {
  const key =
    shortcut.key === 'backspace'
      ? mac
        ? '⌫'
        : t('shortcut.backspace')
      : shortcut.key === 'escape'
        ? t('shortcut.escape')
        : shortcut.key.toUpperCase();
  if (!mac) {
    return [
      shortcut.meta || shortcut.ctrl ? t('shortcut.control') : '',
      shortcut.alt ? t('shortcut.alt') : '',
      shortcut.shift ? t('shortcut.shift') : '',
      key
    ]
      .filter(Boolean)
      .join('+');
  }
  return `${shortcut.ctrl ? '⌃' : ''}${shortcut.alt ? '⌥' : ''}${shortcut.shift ? '⇧' : ''}${
    shortcut.meta ? '⌘' : ''
  }${key}`;
}
