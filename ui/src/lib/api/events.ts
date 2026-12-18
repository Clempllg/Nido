import { isTauri } from './client';

/** Actions emitted by the native menu (ids mirror `src-tauri/src/menu.rs`). */
export type MenuAction = 'settings' | 'new_chat' | 'marketplace' | 'toggle_sidebar';

const MENU_EVENT = 'menu-action';

/** Subscribes to native menu actions. Returns an unsubscribe function (no-op in a browser). */
export async function onMenuAction(handler: (action: MenuAction) => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<MenuAction>(MENU_EVENT, (event) => handler(event.payload));
}
