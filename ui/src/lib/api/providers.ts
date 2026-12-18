import { call } from './client';
import type { ConnectionTest } from './types/ConnectionTest';
import type { DetectedProvider } from './types/DetectedProvider';
import type { NewProvider } from './types/NewProvider';
import type { ProviderConfig } from './types/ProviderConfig';
import type { ProviderKind } from './types/ProviderKind';
import type { ProviderModel } from './types/ProviderModel';
import type { ProviderPatch } from './types/ProviderPatch';

export function listProviders(): Promise<ProviderConfig[]> {
  return call<ProviderConfig[]>('list_providers');
}

/** Adds a provider. An API key, when given, goes to the macOS Keychain. */
export function addProvider(provider: NewProvider): Promise<ProviderConfig> {
  return call<ProviderConfig>('add_provider', { provider });
}

export function updateProvider(id: string, patch: Partial<ProviderPatch>): Promise<ProviderConfig> {
  return call<ProviderConfig>('update_provider', { id, patch });
}

export function removeProvider(id: string): Promise<void> {
  return call<void>('remove_provider', { id });
}

/** Checks a configured provider and records the outcome. */
export function testProvider(id: string): Promise<ConnectionTest> {
  return call<ConnectionTest>('test_provider', { id });
}

/** Checks an address before it is saved; `existingId` reuses that provider's stored key. */
export function testProviderDraft(
  kind: ProviderKind,
  baseUrl: string,
  apiKey?: string | null,
  existingId?: string | null
): Promise<ConnectionTest> {
  return call<ConnectionTest>('test_provider_draft', {
    kind,
    baseUrl,
    apiKey: apiKey ?? null,
    existingId: existingId ?? null
  });
}

export function listProviderModels(id: string): Promise<ProviderModel[]> {
  return call<ProviderModel[]>('list_provider_models', { id });
}

/** Probes the well-known local ports (Ollama, LM Studio). */
export function detectProviders(): Promise<DetectedProvider[]> {
  return call<DetectedProvider[]>('detect_providers');
}
