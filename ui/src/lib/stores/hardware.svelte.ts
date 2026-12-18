import { getHardwareProfile, getMemorySnapshot, rescanHardware } from '#lib/api';
import type { AppError, HardwareProfile, MemorySnapshot } from '#lib/api';

class HardwareStore {
  profile = $state<HardwareProfile | null>(null);
  snapshot = $state<MemorySnapshot | null>(null);
  loading = $state(false);
  error = $state<AppError | null>(null);

  async load(): Promise<void> {
    if (this.profile || this.loading) return;
    await this.#run(getHardwareProfile);
  }

  async rescan(): Promise<boolean> {
    return this.#run(rescanHardware);
  }

  async refreshMemory(): Promise<void> {
    try {
      this.snapshot = await getMemorySnapshot();
    } catch {
      /* memory is informational only */
    }
  }

  async #run(fetcher: () => Promise<HardwareProfile>): Promise<boolean> {
    this.loading = true;
    this.error = null;
    try {
      this.profile = await fetcher();
      void this.refreshMemory();
      return true;
    } catch (error) {
      this.error = error as AppError;
      return false;
    } finally {
      this.loading = false;
    }
  }
}

export const hardware = new HardwareStore();
