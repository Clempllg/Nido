import { settings } from './settings.svelte';

export type ToastKind = 'info' | 'success' | 'error';

export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
}

export const TOAST_TIMEOUT_MS = 4000;

class UiStore {
  settingsOpen = $state(false);
  settingsSection = $state('general');
  modelPickerOpen = $state(false);
  /** Incremented by the delete-chat shortcut; the open chat asks for confirmation. */
  deleteChatRequests = $state(0);
  /** Incremented by the rename-chat menu command; the open chat shows its title field. */
  renameChatRequests = $state(0);
  /** Incremented by the export-chat menu command; the open chat saves a Markdown file. */
  exportChatRequests = $state(0);
  /** Incremented by the model-options menu command; the open chat shows its options panel. */
  modelOptionsRequests = $state(0);
  /** Chat whose deletion awaits confirmation (one dialog for the whole sidebar). */
  chatPendingDelete = $state<{ id: string; title: string } | null>(null);
  /** Chat id whose row should switch to its inline rename field (from the context menu). */
  chatRenameRequest = $state<string | null>(null);
  toasts = $state<Toast[]>([]);
  /** Sidebar state lives in the persisted settings; this is the live mirror. */
  sidebarCollapsed = $derived(settings.value.ui.sidebarCollapsed);

  #nextToastId = 1;

  /** Syncs from persisted settings once they are loaded. */
  restore() {
    this.settingsSection = settings.value.ui.lastSettingsSection;
  }

  requestChatDelete(chat: { id: string; title: string }) {
    this.chatPendingDelete = { id: chat.id, title: chat.title };
  }

  openSettings(section?: string) {
    if (section) this.setSettingsSection(section);
    this.settingsOpen = true;
  }

  closeSettings() {
    this.settingsOpen = false;
  }

  setSettingsSection(section: string) {
    this.settingsSection = section;
    void settings.update({ ui: { lastSettingsSection: section } });
  }

  toggleSidebar() {
    void settings.update({ ui: { sidebarCollapsed: !settings.value.ui.sidebarCollapsed } });
  }

  toast(message: string, kind: ToastKind = 'info'): number {
    const id = this.#nextToastId++;
    this.toasts = [...this.toasts, { id, kind, message }];
    setTimeout(() => this.dismissToast(id), TOAST_TIMEOUT_MS);
    return id;
  }

  dismissToast(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }
}

export const ui = new UiStore();
