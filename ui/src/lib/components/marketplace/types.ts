import type { Estimate, ModelSummary, Quant } from '#lib/api';

/** A rating computed by the backend, e.g. for recommendations. */
export interface CardRating {
  quant: Quant | null;
  estimate: Estimate | null;
  noVariants?: boolean;
}

/** One card of a grid. */
export interface GridEntry {
  summary: ModelSummary;
  rating?: CardRating;
}
