import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ModelSummary, Page, QuickRating } from '#lib/api';

vi.mock('#lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('#lib/api')>();
  return { ...actual, searchModels: vi.fn(), quickRating: vi.fn() };
});

import * as api from '#lib/api';
import { explore, PAGE_SIZE, SEARCH_DEBOUNCE_MS } from './explore.svelte';
import { MAX_CONCURRENT_RATINGS, ratings } from './ratings.svelte';

const searchModels = vi.mocked(api.searchModels);
const quickRating = vi.mocked(api.quickRating);

function summary(repoId: string, sizeBillions: number | null = 8): ModelSummary {
  const [author = '', name = ''] = repoId.split('/');
  return {
    repoId,
    author,
    name,
    downloads: 10,
    likes: 1,
    lastModified: '2026-01-01T00:00:00.000Z',
    tags: ['gguf'],
    pipelineTag: 'text-generation',
    gated: false,
    sizeLabel: sizeBillions === null ? null : `${sizeBillions}B`,
    sizeBillions
  };
}

function page(
  items: ModelSummary[],
  nextCursor: string | null = null,
  stale = false
): Page<ModelSummary> {
  return { items, nextCursor, stale };
}

function rated(
  repoId: string,
  rating: 'good' | 'fair' | 'poor' | 'wontFit',
  tps = 10
): QuickRating {
  return {
    repoId,
    quant: 'Q4_K_M',
    noVariants: false,
    estimate: {
      weightsBytes: 1,
      kvCacheBytes: 1,
      overheadBytes: 1,
      totalBytes: 3,
      budgetBytes: 10,
      memoryRatio: 0.3,
      tokensPerSecond: tps,
      rating,

      gpuLayers: null,
      isApproximate: true,
      contextLength: 8192
    }
  };
}

/** A promise that can be settled from the outside. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  vi.clearAllMocks();
  ratings.reset();
  explore.query = '';
  explore.sort = 'downloads';
  explore.task = 'all';
  explore.size = 'any';
  explore.compat = 'all';
  explore.items = [];
  explore.nextCursor = null;
  explore.loaded = false;
  explore.loading = false;
  explore.error = null;
  explore.moreError = null;
  explore.stale = false;
});

afterEach(() => {
  vi.useRealTimers();
});

describe('ratings store', () => {
  it('runs at most four quick ratings at a time and finishes them all', async () => {
    const gates = new Map<string, ReturnType<typeof deferred<QuickRating>>>();
    quickRating.mockImplementation(({ repoId }: ModelSummary) => {
      const d = deferred<QuickRating>();
      gates.set(repoId, d);
      return d.promise;
    });
    const ids = Array.from({ length: 10 }, (_, i) => `a/m${i}`);
    ids.forEach((id) => ratings.request(summary(id)));
    expect(quickRating).toHaveBeenCalledTimes(MAX_CONCURRENT_RATINGS);
    expect(ids.every((id) => ratings.isPending(id))).toBe(true);

    gates.get('a/m0')?.resolve(rated('a/m0', 'good'));
    await vi.waitFor(() => expect(quickRating).toHaveBeenCalledTimes(MAX_CONCURRENT_RATINGS + 1));
    expect(ratings.rating('a/m0')?.estimate?.rating).toBe('good');

    // Settle everything that is running until the queue drains.
    for (let i = 0; i < 20 && quickRating.mock.calls.length < ids.length; i++) {
      gates.forEach((d, id) => d.resolve(rated(id, 'fair')));
      await Promise.resolve();
    }
    gates.forEach((d, id) => d.resolve(rated(id, 'fair')));
    await vi.waitFor(() => expect(ids.every((id) => !ratings.isPending(id))).toBe(true));
    expect(quickRating).toHaveBeenCalledTimes(ids.length);
  });

  it('never requests the same repository twice', () => {
    quickRating.mockReturnValue(new Promise(() => {}));
    ratings.request(summary('a/b'));
    ratings.request(summary('a/b'));
    expect(quickRating).toHaveBeenCalledOnce();
  });

  it('records failures and can retry them', async () => {
    quickRating.mockRejectedValueOnce({ code: 'NetworkUnavailable', message: 'x', details: null });
    ratings.request(summary('a/b'));
    await vi.waitFor(() => expect(ratings.get('a/b')?.status).toBe('error'));
    quickRating.mockResolvedValueOnce(rated('a/b', 'good'));
    ratings.retry(summary('a/b'));
    await vi.waitFor(() => expect(ratings.get('a/b')?.status).toBe('done'));
  });
});

describe('explore store', () => {
  it('debounces typing into a single search', async () => {
    vi.useFakeTimers();
    searchModels.mockResolvedValue(page([summary('a/qwen')]));
    explore.setQuery('q');
    explore.setQuery('qw');
    explore.setQuery('qwen');
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS - 1);
    expect(searchModels).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(2);
    expect(searchModels).toHaveBeenCalledOnce();
    expect(searchModels.mock.calls[0]?.[0]).toMatchObject({
      query: 'qwen',
      sort: 'downloads',
      task: null,
      cursor: null,
      limit: PAGE_SIZE
    });
    expect(explore.items.map((m) => m.repoId)).toEqual(['a/qwen']);
  });

  it('keeps server results whose repository IDs differ from the submitted query', async () => {
    searchModels.mockResolvedValueOnce(page([summary('a/related-model')]));
    explore.setQuery('code completion');
    await explore.search();
    expect(explore.visible.map((m) => m.repoId)).toEqual(['a/related-model']);
  });

  it('ignores short queries, filters loaded cards, and submits immediately on Enter', async () => {
    vi.useFakeTimers();
    explore.items = [summary('a/qwen'), summary('a/other')];
    explore.setQuery('');
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await explore.search();
    expect(searchModels).not.toHaveBeenCalled();
    explore.setQuery('qw');
    expect(explore.visible.map((m) => m.repoId)).toEqual(['a/qwen']);
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await explore.search();
    expect(searchModels).not.toHaveBeenCalled();
    searchModels.mockResolvedValue(page([summary('a/qwen')]));
    explore.setQuery('qwen');
    await explore.search();
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    expect(searchModels).toHaveBeenCalledTimes(1);
  });

  it('appends pages with the cursor and drops duplicates', async () => {
    searchModels.mockResolvedValueOnce(page([summary('a/one'), summary('a/two')], 'c1'));
    await explore.search(true);
    expect(explore.nextCursor).toBe('c1');
    searchModels.mockResolvedValueOnce(page([summary('a/two'), summary('a/three')], null));
    await explore.loadMore();
    expect(searchModels.mock.calls[1]?.[0]).toMatchObject({ cursor: 'c1' });
    expect(explore.items.map((m) => m.repoId)).toEqual(['a/one', 'a/two', 'a/three']);
    expect(explore.nextCursor).toBeNull();
    await explore.loadMore(); // no more pages: no request
    expect(searchModels).toHaveBeenCalledTimes(2);
  });

  it('ignores the answer of a superseded search', async () => {
    const slow = deferred<Page<ModelSummary>>();
    searchModels.mockReturnValueOnce(slow.promise);
    const first = explore.search(true);
    searchModels.mockResolvedValueOnce(page([summary('a/new')]));
    await explore.search(true);
    slow.resolve(page([summary('a/old')]));
    await first;
    expect(explore.items.map((m) => m.repoId)).toEqual(['a/new']);
    expect(explore.loading).toBe(false);
  });

  it('keeps loaded items when a later page fails and can retry', async () => {
    searchModels.mockResolvedValueOnce(page([summary('a/one')], 'c1'));
    await explore.search(true);
    searchModels.mockRejectedValueOnce({ code: 'HfRateLimited', message: 'x', details: null });
    await explore.loadMore();
    expect(explore.moreError?.code).toBe('HfRateLimited');
    expect(explore.items).toHaveLength(1);
    searchModels.mockResolvedValueOnce(page([summary('a/two')]));
    await explore.loadMore();
    expect(explore.moreError).toBeNull();
    expect(explore.items).toHaveLength(2);
  });

  it('reports the offline state and errors of the first page', async () => {
    searchModels.mockResolvedValueOnce(page([summary('a/one')], null, true));
    await explore.search(true);
    expect(explore.stale).toBe(true);
    searchModels.mockRejectedValueOnce({ code: 'NetworkUnavailable', message: 'x', details: null });
    await explore.search(true);
    expect(explore.error?.code).toBe('NetworkUnavailable');
    expect(explore.items).toEqual([]);
  });

  it('searches again when the task or a server-side sort changes, but not for best fit', async () => {
    searchModels.mockResolvedValue(page([]));
    explore.setTask('text-generation');
    await vi.waitFor(() => expect(searchModels).toHaveBeenCalledTimes(1));
    expect(searchModels.mock.calls[0]?.[0]).toMatchObject({ task: 'text-generation' });
    explore.setSort('trending');
    await vi.waitFor(() => expect(searchModels).toHaveBeenCalledTimes(2));
    expect(searchModels.mock.calls[1]?.[0]).toMatchObject({ sort: 'trending' });
    explore.setSort('bestFit'); // server sort falls back to downloads: one more search
    await vi.waitFor(() => expect(searchModels).toHaveBeenCalledTimes(3));
    expect(searchModels.mock.calls[2]?.[0]).toMatchObject({ sort: 'downloads' });
    explore.setSort('downloads'); // same server sort as best fit: no request
    expect(searchModels).toHaveBeenCalledTimes(3);
  });

  it('filters by size and compatibility using lazy ratings, and sorts by best fit', async () => {
    searchModels.mockResolvedValueOnce(
      page([
        summary('a/small', 1),
        summary('a/mid', 7),
        summary('a/big', 70),
        summary('a/unknown', null)
      ])
    );
    await explore.search(true);
    explore.size = '3to8';
    expect(explore.visible.map((m) => m.repoId)).toEqual(['a/mid']);
    explore.size = 'any';

    explore.compat = 'goodFair';
    expect(explore.visible).toEqual([]); // nothing rated yet
    expect(explore.pendingRatings).toBe(4);

    quickRating.mockImplementation(async ({ repoId: id }: ModelSummary) =>
      id === 'a/small'
        ? rated(id, 'good', 90)
        : id === 'a/mid'
          ? rated(id, 'good', 30)
          : id === 'a/big'
            ? rated(id, 'wontFit', 1)
            : rated(id, 'fair', 12)
    );
    explore.requestNeededRatings();
    await vi.waitFor(() => expect(explore.pendingRatings).toBe(0));
    expect(explore.visible.map((m) => m.repoId)).toEqual(['a/small', 'a/mid', 'a/unknown']);

    explore.compat = 'good';
    expect(explore.visible.map((m) => m.repoId)).toEqual(['a/small', 'a/mid']);

    explore.compat = 'all';
    explore.sort = 'bestFit';
    expect(explore.visible.map((m) => m.repoId)).toEqual([
      'a/small',
      'a/mid',
      'a/unknown',
      'a/big'
    ]);
  });
});
