<script lang="ts">
  import type { Rating } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { pop } from '#lib/motion';
  import { Badge } from '../ui';

  interface Props {
    rating: Rating;
    /** True when the rating is estimated from the model size (shown with a `~` prefix). */
    approximate?: boolean;
    class?: string;
  }

  let { rating, approximate = false, class: className }: Props = $props();

  const tone = { good: 'good', fair: 'fair', poor: 'poor', wontFit: 'wont' } as const;
  const label = $derived(t(`rating.${rating}`));
  const hint = t('rating.estimateHint');
</script>

<span use:pop class="inline-flex" title={approximate ? hint : undefined}>
  <Badge tone={tone[rating]} class={className}>
    <span
      aria-hidden="true"
      class="size-1.5 rounded-full {rating === 'good'
        ? 'bg-good'
        : rating === 'fair'
          ? 'bg-fair'
          : rating === 'poor'
            ? 'bg-poor'
            : 'bg-wont'}"
    ></span>
    {approximate ? '~' : ''}{label}
    {#if approximate}<span class="sr-only">. {hint}</span>{/if}
  </Badge>
</span>
