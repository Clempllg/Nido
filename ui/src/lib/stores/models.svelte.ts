import {
  deleteModel,
  getDiskUsage,
  listInstalledModels,
  revealModelInFinder,
  type AppError,
  type DiskUsage,
  type InstalledModel,
  type Quant
} from '#lib/api';

class ModelsStore {
  items = $state<InstalledModel[]>([]);
  loaded = $state(false);
  loading = $state(false);
  error = $state<AppError | null>(null);
  disk = $state<DiskUsage | null>(null);

  installedIds = $derived(new Set(this.items.map((m) => m.id)));
  installedRepoIds = $derived(new Set(this.items.map((m) => m.repoId)));

  /** True when this exact quantization of the repository is installed. */
  isInstalled(repoId: string, quant: Quant): boolean {
    return this.installedIds.has(`${repoId}:${quant}`);
  }

  /** True when at least one quantization of the repository is installed. */
  hasRepo(repoId: string): boolean {
    return this.installedRepoIds.has(repoId);
  }

  async refresh(): Promise<void> {
    this.loading = true;
    try {
      this.items = await listInstalledModels();
      this.error = null;
    } catch (error) {
      this.error = error as AppError;
    } finally {
      this.loading = false;
      this.loaded = true;
    }
    void this.refreshDisk();
  }

  async refreshDisk(): Promise<void> {
    try {
      this.disk = await getDiskUsage();
    } catch {
      // Disk usage is informative; the list keeps working without it.
    }
  }

  /** Deletes a model and its files, then reloads the list. */
  async remove(id: string): Promise<void> {
    await deleteModel(id);
    await this.refresh();
  }

  reveal(id: string): Promise<void> {
    return revealModelInFinder(id);
  }
}

export const models = new ModelsStore();
