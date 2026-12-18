<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import { cn } from '#lib/utils/cn';

  interface Props extends HTMLAttributes<HTMLDivElement> {
    /** Lifts 2 px with a deeper shadow on hover. */
    interactive?: boolean;
    children?: Snippet;
  }

  let { interactive = false, class: className, children, ...rest }: Props = $props();
</script>

<div
  class={cn(
    'rounded-lg border border-border bg-surface p-4 shadow-sm',
    'transition-[transform,box-shadow] duration-(--dur-fast) ease-standard',
    interactive && 'nido-lift hover:-translate-y-0.5 hover:shadow-md',
    className
  )}
  {...rest}
>
  {@render children?.()}
</div>
