import { SvelteMap } from 'svelte/reactivity';
import { quickRating, type AppError, type QuickRating, type ModelSummary } from '#lib/api';

/** Maximum number of quick ratings computed at the same time (SPEC 6.7). */
export const MAX_CONCURRENT_RATINGS = 4;

export type RatingState =
  | { status: 'pending' }
  | { status: 'done'; rating: QuickRating }
  | { status: 'error'; error: AppError };

/** Lazily computed quick ratings for repositories shown as cards. */
class RatingsStore {
  #entries = new SvelteMap<string, RatingState>();
  #queue: ModelSummary[] = [];
  #running = 0;

  get(repoId: string): RatingState | undefined {
    return this.#entries.get(repoId);
  }

  /** The rating once available. */
  rating(repoId: string): QuickRating | undefined {
    const state = this.#entries.get(repoId);
    return state?.status === 'done' ? state.rating : undefined;
  }

  /** True while the rating is queued or being computed. */
  isPending(repoId: string): boolean {
    return this.#entries.get(repoId)?.status === 'pending';
  }

  /** Queues a rating (no-op when already requested). */
  request(summary: ModelSummary): void {
    const repoId = summary.repoId;
    if (this.#entries.has(repoId)) return;
    this.#entries.set(repoId, { status: 'pending' });
    this.#queue.push(summary);
    this.#pump();
  }

  /** Retries a failed rating. */
  retry(summary: ModelSummary): void {
    const repoId = summary.repoId;
    if (this.#entries.get(repoId)?.status !== 'error') return;
    this.#entries.delete(repoId);
    this.request(summary);
  }

  /** Forgets everything (tests). */
  reset(): void {
    this.#entries.clear();
    this.#queue = [];
  }

  #pump(): void {
    while (this.#running < MAX_CONCURRENT_RATINGS && this.#queue.length > 0) {
      const summary = this.#queue.shift();
      if (summary === undefined) break;
      const repoId = summary.repoId;
      this.#running++;
      quickRating(summary)
        .then((rating) => this.#entries.set(repoId, { status: 'done', rating }))
        .catch((error: AppError) => this.#entries.set(repoId, { status: 'error', error }))
        .finally(() => {
          this.#running--;
          this.#pump();
        });
    }
  }
}

export const ratings = new RatingsStore();
