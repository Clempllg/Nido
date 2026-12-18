import { call, isTauri } from './client';

/** Native window appearance, so vibrancy follows the app theme rather than macOS only. */
export async function setNativeTheme(theme: 'light' | 'dark' | null): Promise<void> {
  if (!isTauri()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().setTheme(theme);
}

/** Opens an https URL in the default browser. */
export async function openExternal(url: string): Promise<void> {
  if (!url.startsWith('https://')) return;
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
