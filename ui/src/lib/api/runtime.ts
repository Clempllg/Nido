import { call, isTauri } from './client';
import type { LoadOptions } from './types/LoadOptions';
import type { RuntimeState } from './types/RuntimeState';

export function getRuntimeState(): Promise<RuntimeState> {
  return call<RuntimeState>('get_runtime_state');
}

/**
 * Loads a model, replacing the current one. Without `loadOptions` the model's saved options
 * (or Settings > Engine) apply. Rejects with `Cancelled` when a newer load superseded it.
 */
export function loadModel(modelId: string, loadOptions?: LoadOptions): Promise<void> {
  return call<void>('load_model', { modelId, loadOptions: loadOptions ?? null });
}

export function unloadModel(): Promise<void> {
  return call<void>('unload_model');
}

/**
 * Subscribes to runtime state changes (a Tauri `Channel` in the app, the in-memory mock in a
 * browser). The current state is delivered first. Resolves to an unsubscribe function.
 */
export async function subscribeRuntime(
  handler: (state: RuntimeState) => void
): Promise<() => void> {
  if (!isTauri()) {
    const { mockRuntimeEvents } = await import('./mockChat');
    return mockRuntimeEvents.subscribe(handler);
  }
  const { Channel } = await import('@tauri-apps/api/core');
  const channel = new Channel<RuntimeState>();
  channel.onmessage = handler;
  await call<void>('subscribe_runtime', { channel });
  return () => {
    channel.onmessage = () => {};
  };
}
