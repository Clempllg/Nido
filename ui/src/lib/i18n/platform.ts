import { isMacPlatform } from '#lib/utils/platform';
import { t, type MessageKey } from './t';

/** Use platform-specific terminology where the platform is known. */
export function platformText(fallback: MessageKey, mac: MessageKey, windows: MessageKey): string {
  if (isMacPlatform()) return t(mac);
  if (typeof navigator !== 'undefined' && /^Win/i.test(navigator.platform)) return t(windows);
  return t(fallback);
}
