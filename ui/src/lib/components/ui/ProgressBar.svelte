<script lang="ts">
  import { cn } from '#lib/utils/cn';
  import { t } from '#lib/i18n/t';

  interface Props {
    /** 0 to 100. `null` shows an indeterminate shimmer. */
    value: number | null;
    label?: string;
    class?: string;
  }

  let { value, label = t('ui.progress'), class: className }: Props = $props();
  const clamped = $derived(value === null ? null : Math.min(100, Math.max(0, value)));
</script>

<div
  role="progressbar"
  aria-label={label}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={clamped ?? undefined}
  class={cn('h-1.5 w-full overflow-hidden rounded-full bg-surface', className)}
>
  <div
    class={cn(
      'h-full rounded-full bg-accent transition-[width] duration-(--dur-base) ease-standard',
      clamped === null && 'nido-shimmer w-full'
    )}
    style:width={clamped === null ? undefined : `${clamped}%`}
  ></div>
</div>
