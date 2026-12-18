import { getRecommendations, type AppError, type RecommendationSection } from '#lib/api';

class RecommendationsStore {
  sections = $state<RecommendationSection[]>([]);
  loading = $state(false);
  loaded = $state(false);
  error = $state<AppError | null>(null);
  /** True when the sections come from an expired cache because Hugging Face is unreachable. */
  stale = $derived(this.sections.some((s) => s.stale));

  /** Loads once; later calls are no-ops unless `force` is set. */
  async load(force = false): Promise<void> {
    if (this.loading || (this.loaded && !force)) return;
    this.loading = true;
    this.error = null;
    try {
      this.sections = await getRecommendations();
      this.loaded = true;
    } catch (error) {
      this.error = error as AppError;
    } finally {
      this.loading = false;
    }
  }
}

export const recommendations = new RecommendationsStore();
