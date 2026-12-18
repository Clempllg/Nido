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
  }

  let { label, size = 'md', class: className, children, ...rest }: Props = $props();
</script>

<Tooltip content={label}>
  {#snippet trigger({ props })}
    <button
      type="button"
      {...props}
      {...rest}
      aria-label={label}
      class={cn(
        'inline-flex shrink-0 items-center justify-center rounded-md text-fg-secondary',
        'transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg',
        'disabled:pointer-events-none disabled:opacity-50',
        size === 'md' ? 'size-(--control-h)' : 'size-(--control-h-sm)',
        className
      )}
    >
      {@render children?.()}
    </button>
  {/snippet}
</Tooltip>
