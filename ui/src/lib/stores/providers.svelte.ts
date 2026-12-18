import {
  addProvider,
  detectProviders,
  listProviderModels,
  listProviders,
  removeProvider,
  testProvider,
  updateProvider,
  type AppError,
  type ConnectionTest,
  type DetectedProvider,
  type NewProvider,
  type ProviderConfig,
  type ProviderModel,
  type ProviderPatch
} from '#lib/api';
import { errorMessage } from '#lib/i18n/errors';
import { ui } from './ui.svelte';

export type ModelsState = 'idle' | 'loading' | 'ready' | 'error';

/** Keeps the first entry of each model id: a server may list one twice, and ids key the lists. */
export function uniqueById(models: ProviderModel[]): ProviderModel[] {
  const seen = new Set<string>();
  return models.filter((m) => !seen.has(m.id) && !!seen.add(m.id));
}

/**
 * External model providers (Ollama, OpenAI-compatible servers). Nido's own runtime is not a
 * provider here: it is the implicit "no provider" (`null`) everywhere ids are used.
 */
class ProvidersStore {
  items = $state<ProviderConfig[]>([]);
  loaded = $state(false);
  error = $state<AppError | null>(null);
  /** Servers found on the default local ports. */
  detected = $state<DetectedProvider[]>([]);
  detecting = $state(false);
  detectedOnce = $state(false);
  modelsById = $state<Record<string, ProviderModel[]>>({});
  modelsState = $state<Record<string, ModelsState>>({});
  modelsError = $state<Record<string, AppError | undefined>>({});
  /** Provider whose models the picker shows; `null` is Nido's own runtime. */
  pickerId = $state<string | null>(null);

  /** The add/edit form of Settings > Providers: closed (`null`), adding or editing one. */
  form = $state<{ mode: 'add' } | { mode: 'edit'; id: string } | null>(null);

  enabled = $derived(this.items.filter((p) => p.enabled));
  /** Servers found on the default ports that are not configured yet. */
  suggestions = $derived(this.detected.filter((d) => d.status === 'connected' && !d.alreadyAdded));

  openAdd() {
    this.form = { mode: 'add' };
  }

  openEdit(id: string) {
    this.form = { mode: 'edit', id };
  }

  closeForm() {
    this.form = null;
  }

  find(id: string | null | undefined): ProviderConfig | undefined {
    return id ? this.items.find((p) => p.id === id) : undefined;
  }

  async refresh(): Promise<void> {
    try {
      this.items = await listProviders();
      this.error = null;
    } catch (error) {
      this.error = error as AppError;
    } finally {
      this.loaded = true;
    }
  }

  async detect(): Promise<void> {
    this.detecting = true;
    try {
      this.detected = await detectProviders();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    } finally {
      this.detecting = false;
      this.detectedOnce = true;
    }
  }

  /** Adds a provider; resolves to it, or `null` when the backend refused (a toast says why). */
  async add(input: NewProvider): Promise<ProviderConfig | null> {
    try {
      const provider = await addProvider(input);
      await this.refresh();
      void this.detect();
      return provider;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return null;
    }
  }

  async update(id: string, patch: Partial<ProviderPatch>): Promise<ProviderConfig | null> {
    try {
      const provider = await updateProvider(id, patch);
      this.items = this.items.map((p) => (p.id === id ? provider : p));
      if (patch.baseUrl != null || patch.enabled != null) delete this.modelsState[id];
      void this.detect();
      return provider;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return null;
    }
  }

  async remove(id: string): Promise<boolean> {
    try {
      await removeProvider(id);
      if (this.pickerId === id) this.pickerId = null;
      delete this.modelsById[id];
      delete this.modelsState[id];
      await this.refresh();
      void this.detect();
      return true;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return false;
    }
  }

  /** Checks a configured provider; the stored status is refreshed from the backend. */
  async test(id: string): Promise<ConnectionTest | null> {
    try {
      const result = await testProvider(id);
      await this.refresh();
      return result;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return null;
    }
  }

  /** Loads the models of a provider (`force` reloads when they are already known). */
  async loadModels(id: string, force = false): Promise<void> {
    if (!force && this.modelsState[id] === 'ready') return;
    if (this.modelsState[id] === 'loading') return;
    this.modelsState[id] = 'loading';
    try {
      this.modelsById[id] = uniqueById(await listProviderModels(id));
      this.modelsState[id] = 'ready';
      this.modelsError[id] = undefined;
    } catch (error) {
      this.modelsState[id] = 'error';
      this.modelsError[id] = error as AppError;
    }
    // The backend records the outcome: keep the connection dots in sync.
    void this.refresh();
  }
}

export const providers = new ProvidersStore();
