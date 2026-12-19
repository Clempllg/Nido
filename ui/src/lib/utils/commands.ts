import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import type { MenuAction } from '#lib/api';
import { chats } from '#lib/stores/chats.svelte';
import { runtime } from '#lib/stores/runtime.svelte';
import { search } from '#lib/stores/search.svelte';
import { ui } from '#lib/stores/ui.svelte';
import type { ShortcutId } from './keyboard';

/** The shortcut-level command each native menu item triggers (ids mirror `menu.rs`). */
export const menuCommands: Record<MenuAction, ShortcutId> = {
  settings: 'settings',
  new_chat: 'newChat',
  export_chat: 'exportChat',
  rename_chat: 'renameChat',
  delete_chat: 'deleteChat',
  find: 'find',
  marketplace: 'marketplace',
  toggle_sidebar: 'toggleSidebar',
  stop_generation: 'stopGeneration',
  regenerate: 'regenerate',
  model_picker: 'modelPicker',
  model_options: 'modelOptions',
  unload_model: 'unloadModel',
  add_files: 'addFiles',
  add_folder: 'addFolder'
};

const inChat = () => page.url.pathname.startsWith('/chat/');

const actions: Partial<Record<ShortcutId, () => void>> = {
  newChat: () => void goto(resolve('/')),
  marketplace: () => void goto(resolve('/marketplace/recommended')),
  settings: () => ui.openSettings(),
  toggleSidebar: () => ui.toggleSidebar(),
  find: () => {
    if (ui.sidebarCollapsed) ui.toggleSidebar();
    search.show();
  },
  deleteChat: () => {
    if (inChat()) ui.deleteChatRequests++;
  },
  renameChat: () => {
    if (inChat()) ui.renameChatRequests++;
  },
  exportChat: () => {
    if (inChat()) ui.exportChatRequests++;
  },
  modelOptions: () => {
    if (inChat()) ui.modelOptionsRequests++;
  },
  modelPicker: () => {
    if (inChat()) ui.modelPickerOpen = !ui.modelPickerOpen;
  },
  regenerate: () => {
    const last = chats.stored.findLast((m) => m.role === 'assistant');
    if (inChat() && last) void chats.regenerate(last.id);
  },
  unloadModel: () => void runtime.unload(),
  addFiles: () => {
    if (inChat()) ui.addFilesRequests++;
  },
  addFolder: () => {
    if (inChat() && !chats.current?.chat.providerId) void chats.chooseFolder();
  }
};

/** Runs a command; returns false when it does not apply (so the key press is left alone). */
export function runCommand(id: ShortcutId): boolean {
  // Stopping is only claimed while an answer is streaming, so Esc keeps closing overlays.
  if (id === 'stopGeneration') {
    if (!chats.generating) return false;
    void chats.stop();
    return true;
  }
  const action = actions[id];
  if (!action) return false;
  action();
  return true;
}
