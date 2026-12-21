/** Whether the current platform uses macOS conventions. */
export function isMacPlatform(): boolean {
  return typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/i.test(navigator.platform);
}

/** Whether the current platform uses Windows window chrome. */
export function isWindowsPlatform(): boolean {
  return typeof document !== 'undefined' && document.documentElement.dataset.windows === 'true';
}

type WindowsClientHints = {
  platform?: string;
  getHighEntropyValues?: (hints: string[]) => Promise<{ platformVersion?: string }>;
};

/** Enables the sidebar tint only when WebView2 reports Windows 11 or later. */
export async function initializeWindowsBackdrop(): Promise<void> {
  if (!isWindowsPlatform()) return;
  const { dataset } = document.documentElement;
  if (dataset.native !== 'true') return;

  // window-vibrancy rejects Mica on Windows 10, and Tauri ignores the error
  // without resetting transparency. Use an opaque fallback unless WebView2
  // confirms Windows 11 via its Universal API Contract version:
  // https://learn.microsoft.com/en-us/microsoft-edge/web-platform/how-to-detect-win11
  const agentData = (navigator as Navigator & { userAgentData?: WindowsClientHints }).userAgentData;
  if (agentData?.platform !== 'Windows') return;

  try {
    const hints = await agentData.getHighEntropyValues?.(['platformVersion']);
    const major = Number(hints?.platformVersion?.split('.')[0]);
    if (Number.isInteger(major) && major >= 13) dataset.windowsMica = 'true';
  } catch {
    // When WebView2 withholds the version, keep the opaque surface.
  }
}
