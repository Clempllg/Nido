import {
  searchModels,
  type AppError,
  type ModelSummary,
  type SearchQuery,
  type SearchSort
} from '#lib/api';
import {
  fitScore,
  matchesCompat,
  matchesSize,
  type CompatFilter,
  type SizeFilter
} from '#lib/utils/modelFilters';
import { ratings } from './ratings.svelte';

export const SEARCH_DEBOUNCE_MS = 600;
export const PAGE_SIZE = 30;

export type ExploreSort = SearchSort | 'bestFit';
/** `pipeline_tag` values offered by the Task filter; `all` applies no filter. */
export type TaskFilter = 'all' | 'text-generation' | 'image-text-to-text';
export const taskFilters: TaskFilter[] = ['all', 'text-generation', 'image-text-to-text'];
export const exploreSorts: ExploreSort[] = ['downloads', 'trending', 'updated', 'bestFit'];

function serverSort(sort: ExploreSort): SearchSort {
  return sort === 'bestFit' ? 'downloads' : sort;
}

class ExploreStore {
  query = $state('');
  sort = $state<ExploreSort>('downloads');
  task = $state<TaskFilter>('all');
  size = $state<SizeFilter>('any');
  compat = $state<CompatFilter>('all');

  items = $state<ModelSummary[]>([]);
  nextCursor = $state<string | null>(null);
  loading = $state(false);
  loadingMore = $state(false);
  loaded = $state(false);
  error = $state<AppError | null>(null);
  /** Failure of a later page; the loaded items stay and the user can retry. */
  moreError = $state<AppError | null>(null);
  stale = $state(false);

  /** Compatibility filtering and the "Best fit" sort need a rating for every loaded model. */
  needsRatings = $derived(this.compat !== 'all' || this.sort === 'bestFit');

  /** Loaded items after the client-side filters and the "Best fit" sort. */
  visible = $derived.by(() => {
    const typed = this.query.trim().toLowerCase();
    const matchesServerQuery = typed === this.#resultsQuery;
    const out = this.items.filter(
      (m) =>
        (matchesServerQuery || m.repoId.toLowerCase().includes(typed)) &&
        matchesSize(m.sizeBillions, this.size) &&
        matchesCompat(ratings.rating(m.repoId), this.compat)
    );
    if (this.sort === 'bestFit') {
      return out.toSorted(
        (a, b) => fitScore(ratings.rating(b.repoId)) - fitScore(ratings.rating(a.repoId))
      );
    }
    return out;
  });

  /** Loaded items whose rating is still needed for the active filter or sort. */
  pendingRatings = $derived(
    this.needsRatings
      ? this.items.filter(
          (m) =>
            matchesSize(m.sizeBillions, this.size) &&
            (ratings.get(m.repoId) === undefined || ratings.isPending(m.repoId))
        ).length
      : 0
  );

  #generation = 0;
  #submittedQuery = '';
  #resultsQuery = $state('');
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** Updates the text and searches after the debounce delay. */
  setQuery(query: string): void {
    this.query = query;
    clearTimeout(this.#timer);
    if (query.trim().length >= 3) {
      this.#timer = setTimeout(() => void this.search(), SEARCH_DEBOUNCE_MS);
    }
  }

  setSort(sort: ExploreSort): void {
    const changedOnServer = serverSort(sort) !== serverSort(this.sort);
    this.sort = sort;
    if (changedOnServer) void this.search(true);
  }

  setTask(task: TaskFilter): void {
    if (task === this.task) return;
    this.task = task;
    void this.search(true);
  }

  /** Requests the ratings the active filter or sort depends on (cards only rate when visible). */
  requestNeededRatings(): void {
    if (!this.needsRatings) return;
    for (const m of this.items) {
      if (matchesSize(m.sizeBillions, this.size)) ratings.request(m.repoId);
    }
  }

  /** Runs a new search from the first page. */
  async search(allowEmpty = false): Promise<void> {
    clearTimeout(this.#timer);
    const query = this.query.trim();
    if (query.length < 3 && !(allowEmpty && query.length === 0)) return;
    this.#submittedQuery = query;
    const generation = ++this.#generation;
    this.loading = true;
    this.loadingMore = false;
    this.error = null;
    this.moreError = null;
    try {
      const page = await searchModels(this.#request(null));
      if (generation !== this.#generation) return;
      this.#resultsQuery = query.toLowerCase();
      this.items = page.items;
      this.nextCursor = page.nextCursor;
      this.stale = page.stale;
      this.loaded = true;
    } catch (error) {
      if (generation !== this.#generation) return;
      this.items = [];
      this.nextCursor = null;
      this.error = error as AppError;
    } finally {
      if (generation === this.#generation) this.loading = false;
    }
  }

  /** Loads the next page (infinite scroll). */
  async loadMore(): Promise<void> {
    if (
      !this.nextCursor ||
      this.loading ||
      this.loadingMore ||
      this.query.trim() !== this.#submittedQuery
    )
      return;
    this.moreError = null;
    const generation = this.#generation;
    this.loadingMore = true;
    try {
      const page = await searchModels(this.#request(this.nextCursor));
      if (generation !== this.#generation) return;
      const known = new Set(this.items.map((m) => m.repoId));
      this.items = [...this.items, ...page.items.filter((m) => !known.has(m.repoId))];
      this.nextCursor = page.nextCursor;
      this.stale = this.stale || page.stale;
    } catch (error) {
      if (generation !== this.#generation) return;
      this.moreError = error as AppError;
    } finally {
      if (generation === this.#generation) this.loadingMore = false;
    }
  }

  /** Loads the first page the first time the Explore tab is shown. */
  async ensureLoaded(): Promise<void> {
    if (!this.loaded && !this.loading) await this.search(true);
  }

  #request(cursor: string | null): Partial<SearchQuery> {
    return {
      query: this.query.trim(),
      sort: serverSort(this.sort),
      task: this.task === 'all' ? null : this.task,
      cursor,
      limit: PAGE_SIZE
    };
  }
}

export const explore = new ExploreStore();
