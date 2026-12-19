import { describe, expect, it, vi } from 'vitest';
import type { QuickRating } from '#lib/api';
import { formatApprox, formatContext, formatCount, formatSpeed } from './format';
import { inView } from './inView';
import { fitScore, matchesCompat, matchesSize } from './modelFilters';

function rating(value: 'good' | 'fair' | 'poor' | 'wontFit', tps: number | null = 10): QuickRating {
  return {
    repoId: 'a/b',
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
      rating: value,

      gpuLayers: null,
      isApproximate: false,
      contextLength: 8192
    }
  };
}

describe('format helpers', () => {
  it('formats counts compactly', () => {
    expect(formatCount(842)).toBe('842');
    expect(formatCount(1_000)).toBe('1k');
    expect(formatCount(12_400)).toBe('12.4k');
    expect(formatCount(841_958)).toBe('842k');
    expect(formatCount(1_042_429)).toBe('1M');
    expect(formatCount(34_959_868)).toBe('35M');
    expect(formatCount(1_250_000)).toBe('1.3M');
  });

  it('formats context lengths and speeds', () => {
    expect(formatContext(4096)).toBe('4K');
    expect(formatContext(131072)).toBe('128K');
    expect(formatContext(512)).toBe('512');
    expect(formatSpeed(27.6)).toBe('28 t/s');
    expect(formatSpeed(27.6, true)).toBe('~28 t/s');
    expect(formatSpeed(null)).toBeNull();
    expect(formatApprox('9 GB', true)).toBe('~9 GB');
    expect(formatApprox('9 GB', false)).toBe('9 GB');
  });
});

describe('size filter', () => {
  it('buckets by billions of parameters with inclusive upper bounds', () => {
    expect(matchesSize(0.5, 'le3')).toBe(true);
    expect(matchesSize(3, 'le3')).toBe(true);
    expect(matchesSize(3, '3to8')).toBe(false);
    expect(matchesSize(8, '3to8')).toBe(true);
    expect(matchesSize(8.2, '8to15')).toBe(true);
    expect(matchesSize(35, '15to35')).toBe(true);
    expect(matchesSize(35.1, 'gt35')).toBe(true);
    expect(matchesSize(70, 'gt35')).toBe(true);
  });

  it('keeps unknown sizes only when no bucket is chosen', () => {
    expect(matchesSize(null, 'any')).toBe(true);
    expect(matchesSize(null, 'le3')).toBe(false);
  });
});

describe('compatibility filter and fit score', () => {
  it('filters by rating', () => {
    expect(matchesCompat(undefined, 'all')).toBe(true);
    expect(matchesCompat(undefined, 'good')).toBe(false);
    expect(matchesCompat(rating('good'), 'good')).toBe(true);
    expect(matchesCompat(rating('fair'), 'good')).toBe(false);
    expect(matchesCompat(rating('fair'), 'goodFair')).toBe(true);
    expect(matchesCompat(rating('poor'), 'goodFair')).toBe(false);
  });

  it('orders good before fair, faster first, unrated last', () => {
    const order = [
      rating('good', 50),
      rating('good', 20),
      rating('fair', 90),
      rating('poor'),
      rating('wontFit')
    ];
    const scores = order.map(fitScore);
    expect([...scores].sort((a, b) => b - a)).toEqual(scores);
    expect(fitScore(undefined)).toBeLessThan(fitScore(rating('wontFit', null)));
  });
});

describe('inView action', () => {
  it('fires immediately where IntersectionObserver is missing', () => {
    const onEnter = vi.fn();
    inView(document.createElement('div'), { onEnter });
    expect(onEnter).toHaveBeenCalledOnce();
  });

  it('fires when the observer reports an intersection, once', () => {
    const callbacks: IntersectionObserverCallback[] = [];
    const disconnect = vi.fn();
    vi.stubGlobal(
      'IntersectionObserver',
      class {
        constructor(cb: IntersectionObserverCallback) {
          callbacks.push(cb);
        }
        observe() {}
        disconnect = disconnect;
      }
    );
    const onEnter = vi.fn();
    inView(document.createElement('div'), { onEnter });
    expect(onEnter).not.toHaveBeenCalled();
    callbacks[0]?.(
      [{ isIntersecting: false } as IntersectionObserverEntry],
      {} as IntersectionObserver
    );
    expect(onEnter).not.toHaveBeenCalled();
    callbacks[0]?.(
      [{ isIntersecting: true } as IntersectionObserverEntry],
      {} as IntersectionObserver
    );
    expect(onEnter).toHaveBeenCalledOnce();
    expect(disconnect).toHaveBeenCalled();
    vi.unstubAllGlobals();
  });
});
