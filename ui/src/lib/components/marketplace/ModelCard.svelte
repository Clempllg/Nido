<script lang="ts">
  import { Download } from '@lucide/svelte';
  import type { ModelSummary } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { appear } from '#lib/motion';
  import { models } from '#lib/stores/models.svelte';
  import { ratings } from '#lib/stores/ratings.svelte';
  import { cn } from '#lib/utils/cn';
  import { formatCount, formatSpeed, modelName } from '#lib/utils/format';
  import { quantQuality, speedFeel } from '#lib/utils/quant';
  import { inView } from '#lib/utils/inView';
  import { Badge, Skeleton } from '../ui';
  import RatingBadge from './RatingBadge.svelte';
  import type { CardRating } from './types';

  interface Props {
    summary: ModelSummary;
    /** Known rating; when omitted the card asks for a quick rating as soon as it is visible. */
    rating?: CardRating;
    /** Position in the list, for the staggered appearance. */
    index?: number;
    onopen: (summary: ModelSummary) => void;
  }

  let { summary, rating, index = 0, onopen }: Props = $props();

  const state = $derived(rating ? undefined : ratings.get(summary.repoId));
  const shown = $derived<CardRating | undefined>(
    rating ?? (state?.status === 'done' ? state.rating : undefined)
  );
  const estimate = $derived(shown?.estimate ?? null);
  const speed = $derived(
    estimate ? formatSpeed(estimate.tokensPerSecond, estimate.isApproximate) : null
  );
  const failed = $derived(state?.status === 'error');
  const quality = $derived(shown?.quant ? quantQuality(shown.quant) : null);
  const feel = $derived(estimate ? speedFeel(estimate.tokensPerSecond) : null);
  const name = $derived(modelName(summary.name));

  function onEnter() {
    if (!rating) ratings.request(summary);
  }
</script>

<button
  type="button"
  use:appear={{ index }}
  use:inView={{ onEnter }}
  onclick={() => onopen(summary)}
  class={cn(
    'nido-lift flex w-full flex-col gap-3 rounded-lg border border-border bg-surface p-4 text-left shadow-sm',
    'transition-[transform,box-shadow] duration-(--dur-fast) ease-standard hover:-translate-y-0.5 hover:shadow-md'
  )}
>
  <div class="min-w-0">
    <p class="truncate text-sm font-semibold text-fg" title={summary.repoId}>{name}</p>
    <p class="truncate text-xs text-fg-secondary">{summary.author}</p>
  </div>

  <div class="flex min-h-6 flex-wrap items-center gap-1.5">
    {#if estimate}
      <RatingBadge rating={estimate.rating} approximate={estimate.isApproximate} />
      {#if shown?.quant}
        <span
          class="text-xs text-fg-secondary"
          title={t('marketplace.card.bestVariant', { quant: shown.quant })}
        >
          {quality ? t(`quant.quality.${quality}`) : shown.quant}
        </span>
      {/if}
      {#if speed}
        <span
          class="ml-auto text-xs font-medium text-fg tabular-nums"
          title={estimate.isApproximate ? t('rating.estimateHint') : undefined}
        >
          {#if feel}{t(`quant.speed.${feel}`)}
            <span class="font-normal text-fg-secondary">{speed}</span>
          {:else}{speed}{/if}
        </span>
      {/if}
    {:else if shown?.noVariants}
      <span class="text-xs text-fg-secondary">{t('marketplace.card.noVariants')}</span>
    {:else if failed || shown}
      <span class="text-xs text-fg-secondary">{t('marketplace.card.ratingUnavailable')}</span>
    {:else}
      <Skeleton class="h-5 w-24" />
      <span class="sr-only">{t('marketplace.card.ratingPending')}</span>
    {/if}
  </div>

  <div class="mt-auto flex items-center gap-2 text-xs text-fg-secondary">
    {#if summary.sizeLabel}<Badge>{summary.sizeLabel}</Badge>{/if}
    {#if summary.gated}<Badge tone="fair">{t('marketplace.card.gated')}</Badge>{/if}
    {#if models.hasRepo(summary.repoId)}
      <Badge tone="good">{t('marketplace.card.installed')}</Badge>
    {/if}
    <span class="ml-auto inline-flex items-center gap-1 tabular-nums">
      <Download class="size-3" aria-hidden="true" />
      {t('marketplace.card.downloads', { count: formatCount(summary.downloads) })}
    </span>
  </div>
</button>
