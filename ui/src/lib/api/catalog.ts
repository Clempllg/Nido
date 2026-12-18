import { call } from './client';
import type { Estimate } from './types/Estimate';
import type { ModelDetails } from './types/ModelDetails';
import type { ModelSummary } from './types/ModelSummary';
import type { Page } from './types/Page';
import type { Quant } from './types/Quant';
import type { QuickRating } from './types/QuickRating';
import type { RecommendationSection } from './types/RecommendationSection';
import type { SearchQuery } from './types/SearchQuery';
import type { VariantEstimate } from './types/VariantEstimate';

export function searchModels(query: Partial<SearchQuery> = {}): Promise<Page<ModelSummary>> {
  return call<Page<ModelSummary>>('search_models', { query });
}

export function getModelDetails(repoId: string): Promise<ModelDetails> {
  return call<ModelDetails>('get_model_details', { repoId });
}

export function estimateVariant(
  repoId: string,
  quant: Quant,
  contextLength?: number
): Promise<Estimate> {
  return call<Estimate>('estimate_variant', { repoId, quant, contextLength });
}

export function estimateVariants(
  repoId: string,
  contextLength?: number
): Promise<VariantEstimate[]> {
  return call<VariantEstimate[]>('estimate_variants', { repoId, contextLength });
}

export function quickRating(summary: ModelSummary): Promise<QuickRating> {
  return call<QuickRating>('quick_rating', { summary });
}

export function getRecommendations(): Promise<RecommendationSection[]> {
  return call<RecommendationSection[]>('get_recommendations');
}

export function hfRetryAfterSeconds(): Promise<number> {
  return call<number>('hf_retry_after_seconds');
}
