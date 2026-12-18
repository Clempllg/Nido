<script lang="ts">
  import { cn } from '#lib/utils/cn';
  import { t } from '#lib/i18n/t';

  interface Props {
    /** 0 to 100. `null` spins. */
    value: number | null;
    size?: number;
    label?: string;
    /** Colour of the progress arc. */
    tone?: 'accent' | 'good';
    /** Keep rotating even with a known value (the arc of an indeterminate ring completing). */
    spinning?: boolean;
    /** Duration of the arc fill, in ms (default: the base duration token). */
    fillMs?: number;
    class?: string;
  }

  let {
    value,
    size = 20,
    label = t('ui.progress'),
    tone = 'accent',
    spinning,
    fillMs,
    class: className
  }: Props = $props();

  const stroke = 2.5;
  const radius = $derived((size - stroke) / 2);
  const circumference = $derived(2 * Math.PI * radius);
  const offset = $derived(circumference * (1 - (value === null ? 0.25 : value / 100)));
</script>

<svg
  role="progressbar"
  aria-label={label}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={value ?? undefined}
  width={size}
  height={size}
  viewBox="0 0 {size} {size}"
  class={cn('shrink-0 -rotate-90', (spinning ?? value === null) && 'nido-spin', className)}
>
  <circle
    cx={size / 2}
    cy={size / 2}
    r={radius}
    fill="none"
    stroke="var(--border-strong)"
    stroke-width={stroke}
  />
  <circle
    cx={size / 2}
    cy={size / 2}
    r={radius}
    fill="none"
    stroke-width={stroke}
    stroke-linecap="round"
    stroke-dasharray={circumference}
    stroke-dashoffset={offset}
    style="stroke: {tone === 'good'
      ? 'var(--good)'
      : 'var(--accent-text)'}; transition: stroke-dashoffset {fillMs === undefined
      ? 'var(--dur-base)'
      : `${fillMs}ms`} var(--ease-standard), stroke {fillMs === undefined
      ? 'var(--dur-base)'
      : `${fillMs}ms`} var(--ease-standard)"
  />
</svg>
