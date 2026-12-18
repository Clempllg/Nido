import { invoke } from '@tauri-apps/api/core';
import type { AppError } from './types/AppError';
import type { ErrorCode } from './types/ErrorCode';

/** True when running inside the Tauri webview (false in a plain browser, e.g. `pnpm dev`). */
export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

function isAppError(value: unknown): value is AppError {
  return (
    typeof value === 'object' &&
    value !== null &&
    typeof (value as AppError).code === 'string' &&
    typeof (value as AppError).message === 'string'
  );
}

/** Normalizes anything thrown by `invoke` into an `AppError`. */
export function toAppError(error: unknown, fallback: ErrorCode = 'Unknown'): AppError {
  if (isAppError(error))
    return { code: error.code, message: error.message, details: error.details ?? null };
  const message = error instanceof Error ? error.message : String(error);
  return { code: fallback, message, details: null };
}

/**
 * Calls a Tauri command. Outside Tauri it falls back to the in-memory/localStorage mock so the
 * UI can be developed and tested in a regular browser.
 */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    const { mockInvoke } = await import('./mock');
    try {
      return await mockInvoke<T>(command, args);
    } catch (error) {
      throw toAppError(error);
    }
  }
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw toAppError(error);
  }
}
