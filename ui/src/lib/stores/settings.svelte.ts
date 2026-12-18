import { defaultSettings, getSettings, mergeSettings, updateSettings } from '#lib/api';
import type { AppError, Settings, SettingsPatch } from '#lib/api';
import { reduced } from '#lib/motion';

type ErrorListener = (error: AppError) => void;

class SettingsStore {
  value = $state<Settings>(structuredClone(defaultSettings));
  loaded = $state(false);

  #queue: Promise<unknown> = Promise.resolve();
  #onError: ErrorListener = () => {};

  /** Called with save failures so the UI layer can show a toast without a store cycle. */
  onError(listener: ErrorListener) {
    this.#onError = listener;
  }

  async load(): Promise<void> {
    try {
      this.#apply(await getSettings());
    } catch (error) {
      this.#onError(error as AppError);
    } finally {
      this.loaded = true;
    }
  }

  /**
   * Optimistic update: the UI changes immediately, the backend call is queued behind earlier
   * ones (so responses cannot arrive out of order), and the previous value is restored if the
   * backend rejects the change.
   */
  update(patch: SettingsPatch): Promise<void> {
    const previous = $state.snapshot(this.value) as Settings;
    this.#apply(mergeSettings(this.value, patch));
    const run = async () => {
      try {
        const saved = await updateSettings(patch);
        // Only adopt the authoritative value when no newer optimistic change is pending.
        if (this.#pending === 1) this.#apply(saved);
      } catch (error) {
        this.#apply(mergeSettings(this.value, revertPatch(previous, patch)));
        this.#onError(error as AppError);
      } finally {
        this.#pending--;
      }
    };
    this.#pending++;
    this.#queue = this.#queue.then(run, run);
    return this.#queue as Promise<void>;
  }

  #pending = 0;

  #apply(next: Settings) {
    this.value = next;
    reduced.setting = next.accessibility.reduceMotion;
  }
}

/** Builds a patch restoring the keys touched by `patch` to their previous values. */
function revertPatch(previous: Settings, patch: SettingsPatch): SettingsPatch {
  const walk = (prev: unknown, p: unknown): unknown => {
    if (typeof p === 'object' && p !== null && !Array.isArray(p)) {
      const out: Record<string, unknown> = {};
      for (const key of Object.keys(p)) {
        out[key] = walk(
          (prev as Record<string, unknown> | undefined)?.[key],
          (p as Record<string, unknown>)[key]
        );
      }
      return out;
    }
    return prev;
  };
  return walk(previous, patch) as SettingsPatch;
}

export const settings = new SettingsStore();
