<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import { cn } from '#lib/utils/cn';
  import Tooltip from './Tooltip.svelte';

  interface Props extends HTMLButtonAttributes {
    /** Accessible name; also shown as a tooltip. */
    label: string;
    size?: 'sm' | 'md';
    children?: Snippet;
    /** The button element (bindable), e.g. to hand focus back to it later. */
    ref?: HTMLButtonElement | null;
  }

  let {
    label,
    size = 'md',
    class: className,
    children,
    ref = $bindable(null),
    ...rest
  }: Props = $props();
</script>

<Tooltip content={label}>
  {#snippet trigger({ props })}
    <button
      bind:this={ref}
      type="button"
      {...props}
      {...rest}
      aria-label={label}
      class={cn(
        'inline-flex shrink-0 items-center justify-center rounded-md text-fg-secondary',
        'transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg',
        'disabled:pointer-events-none disabled:opacity-50',
        size === 'md' ? 'size-(--control-h)' : 'nido-hit size-(--control-h-sm)',
        className
      )}
    >
      {@render children?.()}
    </button>
  {/snippet}
</Tooltip>
