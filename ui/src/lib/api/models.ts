import { call } from './client';
import type { DiskUsage } from './types/DiskUsage';
import type { InstalledModel } from './types/InstalledModel';

export function listInstalledModels(): Promise<InstalledModel[]> {
  return call<InstalledModel[]>('list_installed_models');
}

export function deleteModel(id: string): Promise<void> {
  return call<void>('delete_model', { id });
}

export function revealModelInFinder(id: string): Promise<void> {
  return call<void>('reveal_model_in_finder', { id });
}

export function getDiskUsage(): Promise<DiskUsage> {
  return call<DiskUsage>('get_disk_usage');
}

export function revealModelsDirectory(): Promise<void> {
  return call<void>('reveal_models_directory');
}

/** Opens the native folder picker; resolves to the chosen path or `null` if cancelled. */
export function pickModelsDirectory(): Promise<string | null> {
  return call<string | null>('pick_models_directory');
}

/** Stores the Hugging Face token in the macOS Keychain; `null` or empty removes it. */
export function setHfToken(token: string | null): Promise<void> {
  return call<void>('set_hf_token', { token });
}

/** Whether a token is stored. The token itself is never readable from the UI. */
export function hasHfToken(): Promise<boolean> {
  return call<boolean>('has_hf_token');
}
