import {
  getRuntimeState,
  loadModel,
  subscribeRuntime,
  unloadModel,
  type AppError,
  type LoadOptions,
  type RuntimeState
} from '#lib/api';
import { errorMessage } from '#lib/i18n/errors';
import { models } from './models.svelte';
import { ui } from './ui.svelte';

const TICK_MS = 100;

/** The inference runtime as seen by the UI (SPEC 4.6, 6.1). */
class RuntimeStore {
  state = $state<RuntimeState>({ kind: 'idle' });
  /** Estimated load progress, 0 to 100; `null` when nothing is loading. */
  progress = $state<number | null>(null);

  /** Id of the model that is loaded or loading (not of a failed one). */
  activeModel = $derived(
    this.state.kind === 'ready' || this.state.kind === 'loading' ? this.state.modelId : null
  );
  isReady = $derived(this.state.kind === 'ready');
  isLoading = $derived(this.state.kind === 'loading');
  /** Display name of the active model. */
  activeModelName = $derived(
    models.items.find((m) => m.id === this.activeModel)?.displayName ?? this.activeModel
  );
  /** Load options of the ready model. */
  loadOptions = $derived(this.state.kind === 'ready' ? this.state.loadOptions : null);

  #unsubscribe: (() => void) | null = null;
  #starting: Promise<void> | null = null;
  #timer: ReturnType<typeof setInterval> | null = null;

  /** Reads the current state and starts following changes. Safe to call more than once. */
  init(): Promise<void> {
    this.#starting ??= this.#init();
    return this.#starting;
  }

  async #init(): Promise<void> {
    try {
      this.#unsubscribe = await subscribeRuntime((state) => this.apply(state));
      this.apply(await getRuntimeState());
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  /** Applies a state change coming from the backend. */
  apply(next: RuntimeState) {
    const previous = this.state;
    this.state = next;
    this.#syncProgress();
    // A load failure is reported by the `load` call itself; a crash is not.
    if (
      next.kind === 'error' &&
      previous.kind !== 'error' &&
      next.error.code === 'RuntimeCrashed'
    ) {
      ui.toast(errorMessage(next.error), 'error');
    }
  }

  #syncProgress() {
    const s = this.state;
    if (this.#timer) clearInterval(this.#timer);
    this.#timer = null;
    if (s.kind !== 'loading') {
      this.progress = null;
      return;
    }
    const tick = () => {
      const elapsed = Date.now() - s.startedAtMs;
      // Never reach 100% before the server answers: snap to 100% only on `ready`.
      this.progress = Math.min(95, (elapsed / Math.max(s.estimatedMs, 1)) * 100);
    };
    tick();
    this.#timer = setInterval(tick, TICK_MS);
  }

  /** Loads a model. Resolves to true on success; errors are reported with a toast. */
  async load(modelId: string, options?: LoadOptions): Promise<boolean> {
    try {
      await loadModel(modelId, options);
      return true;
    } catch (error) {
      const e = error as AppError;
      if (e.code !== 'Cancelled') ui.toast(errorMessage(e), 'error');
      return false;
    }
  }

  async unload(): Promise<void> {
    try {
      await unloadModel();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  /** Stops listening (tests). */
  dispose() {
    this.#unsubscribe?.();
    this.#unsubscribe = null;
    this.#starting = null;
    if (this.#timer) clearInterval(this.#timer);
    this.#timer = null;
  }
}

export const runtime = new RuntimeStore();
