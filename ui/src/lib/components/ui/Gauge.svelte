<script lang="ts">
  import { cn } from '#lib/utils/cn';
  import { t } from '#lib/i18n/t';

  interface Props {
    used: number;
    total: number;
    /** Text such as "9.2 GB of 13.5 GB". */
    caption?: string;
    class?: string;
  }

  let { used, total, caption, class: className }: Props = $props();

  const ratio = $derived(total > 0 ? used / total : 1);
  // Same thresholds as memory ratings: <= 70% good, <= 90% fair, otherwise poor/won't fit.
  const tone = $derived(
    ratio > 1 ? 'bg-wont' : ratio > 0.9 ? 'bg-poor' : ratio > 0.7 ? 'bg-fair' : 'bg-good'
  );
  const percent = $derived(Math.min(100, Math.round(ratio * 100)));
</script>

<div class={cn('flex flex-col gap-1', className)}>
  <div
    role="meter"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={percent}
    aria-label={caption ?? t('ui.progress')}
    class="h-2 w-full overflow-hidden rounded-full bg-surface"
  >
    <div
      class={cn(
        'h-full rounded-full transition-[width,background-color] duration-(--dur-base) ease-standard',
        tone
      )}
      style:width="{percent}%"
    ></div>
  </div>
  {#if caption}
    <p class="text-xs text-fg-secondary">{caption}</p>
  {/if}
</div>
