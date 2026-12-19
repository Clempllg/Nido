import { modelName } from '#lib/utils/format';
import {
  cancelDownload,
  hasHfToken,
  listDownloads,
  pauseDownload,
  resumeDownload,
  setHfToken,
  startDownload,
  subscribeDownloads,
  type AppError,
  type DownloadEvent,
  type DownloadJob,
  type JobId,
  type Quant
} from '#lib/api';
import { errorMessage } from '#lib/i18n/errors';
import { t } from '#lib/i18n/t';
import { models } from './models.svelte';
import { ui } from './ui.svelte';

/** Jobs that still need the user's attention or the network. */
function unfinished(job: DownloadJob): boolean {
  const kind = job.state.kind;
  return kind === 'queued' || kind === 'downloading' || kind === 'verifying' || kind === 'paused';
}

function displayName(job: DownloadJob): string {
  return modelName(job.repoId.split('/')[1] ?? job.repoId);
}

class DownloadsStore {
  jobs = $state<Record<string, DownloadJob>>({});
  hasToken = $state(false);
  loaded = $state(false);

  /** Jobs, oldest first. */
  list = $derived(Object.values(this.jobs).sort((a, b) => a.createdAt - b.createdAt));
  activeCount = $derived(this.list.filter(unfinished).length);

  #unsubscribe: (() => void) | null = null;
  #starting: Promise<void> | null = null;

  /** Loads the current jobs and starts listening for changes. Safe to call more than once. */
  init(): Promise<void> {
    this.#starting ??= this.#init();
    return this.#starting;
  }

  async #init(): Promise<void> {
    try {
      // Subscribe first so nothing that happens during the snapshot is lost.
      this.#unsubscribe = await subscribeDownloads((event) => this.apply(event));
      const [jobs, hasToken] = await Promise.all([listDownloads(), hasHfToken()]);
      for (const job of jobs) this.jobs[job.id] ??= job;
      this.hasToken = hasToken;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    } finally {
      this.loaded = true;
    }
  }

  /** Stops listening and forgets everything (tests). */
  reset(): void {
    this.#unsubscribe?.();
    this.#unsubscribe = null;
    this.#starting = null;
    this.jobs = {};
    this.loaded = false;
    this.hasToken = false;
  }

  /** Applies a backend event and reacts to state transitions. */
  apply(event: DownloadEvent): void {
    if (event.kind === 'removed') {
      delete this.jobs[event.id];
      return;
    }
    const before = this.jobs[event.job.id]?.state.kind;
    const job = event.job;
    this.jobs[job.id] = job;
    const now = job.state.kind;
    if (now === before) return;
    if (now === 'completed') {
      void models.refresh();
      ui.toast(t('downloads.toast.installed', { name: displayName(job) }), 'success');
    } else if (now === 'failed' && job.state.kind === 'failed') {
      ui.toast(errorMessage(job.state.error), 'error');
    }
  }

  /** The job of this model that is not finished yet, if any. */
  forModel(repoId: string, quant: Quant | null): DownloadJob | null {
    if (!quant) return null;
    return this.list.find((j) => j.repoId === repoId && j.quant === quant) ?? null;
  }

  /** Starts a download; failures are reported with a toast. Resolves to the job id. */
  async start(repoId: string, quant: Quant): Promise<JobId | null> {
    try {
      return await startDownload(repoId, quant);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return null;
    }
  }

  pause(id: JobId): Promise<void> {
    return this.#run(() => pauseDownload(id));
  }

  resume(id: JobId): Promise<void> {
    return this.#run(() => resumeDownload(id));
  }

  /** Cancels a download (and deletes its partial files) or dismisses a finished one. */
  cancel(id: JobId): Promise<void> {
    return this.#run(() => cancelDownload(id));
  }

  /** Stores or removes the Hugging Face token (Keychain, never kept in the UI). */
  async saveToken(token: string | null): Promise<boolean> {
    try {
      await setHfToken(token);
      this.hasToken = await hasHfToken();
      return true;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return false;
    }
  }

  async #run(action: () => Promise<void>): Promise<void> {
    try {
      await action();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }
}

export const downloads = new DownloadsStore();
export { displayName as downloadName };
