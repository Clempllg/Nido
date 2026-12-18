import {
  estimateVariants,
  getModelDetails,
  type AppError,
  type ModelDetails,
  type ModelSummary,
  type Quant,
  type VariantEstimate
} from '#lib/api';
import { settings } from './settings.svelte';

/** Context lengths offered by the selector (SPEC 6.7). */
export const CONTEXT_CHOICES = [4096, 8192, 16384, 32768] as const;

class ModelDetailStore {
  open = $state(false);
  /** List-level information shown while the details load. */
  summary = $state<ModelSummary | null>(null);
  details = $state<ModelDetails | null>(null);
  estimates = $state<VariantEstimate[]>([]);
  loading = $state(false);
  estimating = $state(false);
  error = $state<AppError | null>(null);
  estimateError = $state<AppError | null>(null);
  contextLength = $state<number>(8192);
  selectedQuant = $state<Quant | null>(null);

  /** Context options that make sense for the loaded model (never above its maximum). */
  contextOptions = $derived.by(() => {
    const max = this.details?.contextLength ?? null;
    const options: number[] = CONTEXT_CHOICES.filter((c) => max === null || c <= max);
    if (!options.includes(this.contextLength)) options.push(this.contextLength);
    return options.sort((a, b) => a - b);
  });

  selected = $derived(this.estimates.find((e) => e.quant === this.selectedQuant) ?? null);
  recommended = $derived(this.estimates.find((e) => e.recommended) ?? null);
  stale = $derived(this.details?.stale ?? false);

  #generation = 0;
  #userSelected = false;

  /** Opens the panel for a repository and loads details and estimates. */
  async show(summary: ModelSummary): Promise<void> {
    const generation = ++this.#generation;
    this.open = true;
    this.summary = summary;
    this.details = null;
    this.estimates = [];
    this.error = null;
    this.estimateError = null;
    this.selectedQuant = null;
    this.#userSelected = false;
    this.contextLength = settings.value.engine.estimateContextLength;
    this.loading = true;
    try {
      const [details] = await Promise.all([
        getModelDetails(summary.repoId),
        this.#estimate(summary.repoId, generation)
      ]);
      if (generation !== this.#generation) return;
      this.details = details;
      // Prefer a split download when the automatic choice is a large single file,
      // provided the alternative has at least the same device-fit rating.
      const chosen = details.variants.find((v) => v.quant === this.selectedQuant);
      const chosenEstimate = this.estimates.find((e) => e.quant === this.selectedQuant);
      const tiers: Record<string, number> = { good: 3, fair: 2, poor: 1, wontFit: 0 };
      if (
        !this.#userSelected &&
        chosenEstimate?.recommended &&
        chosen?.files.length === 1 &&
        chosen.files[0].size >= 50_000_000_000
      ) {
        const tier = tiers[chosenEstimate.estimate.rating] ?? -1;
        const split = this.estimates.find(
          (e) =>
            (tiers[e.estimate.rating] ?? -1) >= tier &&
            details.variants.some(
              (v) =>
                v.quant === e.quant && v.files.length > 1 && v.files.every((f) => f.split !== null)
            )
        );
        if (split) this.selectedQuant = split.quant;
      }
      this.summary = details.summary;
    } catch (error) {
      if (generation !== this.#generation) return;
      this.error = error as AppError;
    } finally {
      if (generation === this.#generation) this.loading = false;
    }
  }

  /** Closes the panel; the loaded data stays so the exit animation keeps its content. */
  close(): void {
    this.open = false;
  }

  select(quant: Quant): void {
    this.#userSelected = true;
    this.selectedQuant = quant;
  }

  /** Re-estimates every variant at another context length. */
  async setContextLength(contextLength: number): Promise<void> {
    if (contextLength === this.contextLength || !this.summary) return;
    this.contextLength = contextLength;
    await this.#estimate(this.summary.repoId, this.#generation);
  }

  async retry(): Promise<void> {
    if (this.summary) await this.show(this.summary);
  }

  async #estimate(repoId: string, generation: number): Promise<void> {
    this.estimating = true;
    this.estimateError = null;
    const requested = this.contextLength;
    try {
      const estimates = await estimateVariants(repoId, requested);
      if (generation !== this.#generation || requested !== this.contextLength) return;
      this.estimates = estimates;
      const stillThere = estimates.some((e) => e.quant === this.selectedQuant);
      if (!stillThere) {
        this.selectedQuant = (estimates.find((e) => e.recommended) ?? estimates[0])?.quant ?? null;
      }
    } catch (error) {
      if (generation !== this.#generation) return;
      this.estimateError = error as AppError;
    } finally {
      if (generation === this.#generation && requested === this.contextLength) {
        this.estimating = false;
      }
    }
  }
}

export const modelDetail = new ModelDetailStore();
