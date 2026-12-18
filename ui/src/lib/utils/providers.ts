import type { ConnectionStatus, ProviderKind } from '#lib/api';
import type { MessageKey } from '#lib/i18n/t';

/** Dot status for a connection status (see `StatusDot`). */
export function dotStatus(status: ConnectionStatus): 'ready' | 'error' | 'idle' {
  if (status === 'connected') return 'ready';
  if (status === 'unknown') return 'idle';
  return 'error';
}

export function statusKey(status: ConnectionStatus): MessageKey {
  return `settings.providers.status.${status}` as MessageKey;
}

/** `host:port` of a provider address, for messages. */
export function hostOf(baseUrl: string): string {
  try {
    return new URL(baseUrl).host;
  } catch {
    return baseUrl;
  }
}

/** Logo kind of a provider (`null` is Nido's own runtime). */
export function logoKind(
  provider: { kind: ProviderKind } | null | undefined
): ProviderKind | 'nido' {
  return provider?.kind ?? 'nido';
}

/** Whether an address typed by the user points at this Mac (best effort, for the privacy note). */
export function isLoopbackUrl(input: string): boolean {
  const text = input.trim();
  if (!text) return true;
  try {
    const host = new URL(text.includes('://') ? text : `http://${text}`).hostname;
    return host === 'localhost' || host === '[::1]' || /^127(\.\d{1,3}){3}$/.test(host);
  } catch {
    return true;
  }
}

/** The host to show in the privacy note for a typed address. */
export function typedHost(input: string): string {
  const text = input.trim();
  try {
    return new URL(text.includes('://') ? text : `http://${text}`).host;
  } catch {
    return text;
  }
}
