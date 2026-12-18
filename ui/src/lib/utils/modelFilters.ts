import type { QuickRating } from '#lib/api';

export type SizeFilter = 'any' | 'le3' | '3to8' | '8to15' | '15to35' | 'gt35';
export type CompatFilter = 'all' | 'goodFair' | 'good';

export const sizeFilters: SizeFilter[] = ['any', 'le3', '3to8', '8to15', '15to35', 'gt35'];
export const compatFilters: CompatFilter[] = ['all', 'goodFair', 'good'];

/** Upper bounds in billions of parameters (inclusive); `null` = unbounded. */
const SIZE_RANGES: Record<SizeFilter, [number, number | null]> = {
  any: [0, null],
  le3: [0, 3],
  '3to8': [3, 8],
  '8to15': [8, 15],
  '15to35': [15, 35],
  gt35: [35, null]
};

/** Whether a model of `billions` parameters is in the bucket. Unknown sizes only match `any`. */
export function matchesSize(billions: number | null, filter: SizeFilter): boolean {
  if (filter === 'any') return true;
  if (billions === null) return false;
  const [min, max] = SIZE_RANGES[filter];
  return billions > min && (max === null || billions <= max);
}

/** Whether a quick rating passes the compatibility filter. */
export function matchesCompat(rating: QuickRating | undefined, filter: CompatFilter): boolean {
  if (filter === 'all') return true;
  const value = rating?.estimate?.rating;
  if (value === 'good') return true;
  return filter === 'goodFair' && value === 'fair';
}

/** Sort key for "Best fit": better rating first, then faster. Unrated sorts last. */
export function fitScore(rating: QuickRating | undefined): number {
  const estimate = rating?.estimate;
  if (!estimate) return -1;
  const tier = { good: 3, fair: 2, poor: 1, wontFit: 0 }[estimate.rating];
  return tier * 100_000 + Math.min(estimate.tokensPerSecond ?? 0, 99_999);
}
