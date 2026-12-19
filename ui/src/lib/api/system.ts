import { call, isTauri } from './client';

/** Native window appearance, so vibrancy follows the app theme rather than macOS only. */
export async function setNativeTheme(theme: 'light' | 'dark' | null): Promise<void> {
  if (!isTauri()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().setTheme(theme);
}

/** What the native menu needs to enable or disable the chat commands. */
export interface MenuState {
  chatOpen: boolean;
  generating: boolean;
  hasResponse: boolean;
  modelLoaded: boolean;
  /** The open chat runs on Nido's local runtime, so it accepts a context folder. */
  folderAllowed: boolean;
  sidebarVisible: boolean;
}

/** Enables or disables the native menu's chat commands (no-op outside Tauri). */
export async function setMenuState(state: MenuState): Promise<void> {
  if (!isTauri()) return;
  await call<void>('set_menu_state', { ...state });
}

/** Opens an https URL in the default browser. */
export async function openExternal(url: string): Promise<void> {
  if (!/^https:\/\//i.test(url)) return;
  if (!isTauri()) {
    window.open(url, '_blank', 'noopener,noreferrer');
    return;
  }
  const { openUrl } = await import('@tauri-apps/plugin-opener');
  await openUrl(url);
}

/** Shows the folder holding the log files in Finder. */
export function openLogsFolder(): Promise<void> {
  return call<void>('open_logs_folder');
}

/** Returns the text of the bundled third-party notices. */
export function readThirdPartyNotices(): Promise<string> {
  return call<string>('read_third_party_notices');
}
