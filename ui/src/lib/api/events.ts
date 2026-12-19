import { isTauri } from './client';

/** Actions emitted by the native menu (ids mirror `src-tauri/src/menu.rs`). */
export type MenuAction =
  | 'settings'
  | 'new_chat'
  | 'export_chat'
  | 'rename_chat'
  | 'delete_chat'
  | 'find'
  | 'marketplace'
  | 'toggle_sidebar'
  | 'stop_generation'
  | 'regenerate'
  | 'model_picker'
  | 'model_options'
  | 'unload_model'
  | 'add_files'
  | 'add_folder';

const MENU_EVENT = 'menu-action';

/** Subscribes to native menu actions. Returns an unsubscribe function (no-op in a browser). */
export async function onMenuAction(handler: (action: MenuAction) => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<MenuAction>(MENU_EVENT, (event) => handler(event.payload));
}
