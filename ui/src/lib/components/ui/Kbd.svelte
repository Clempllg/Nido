<script lang="ts">
  import type { Snippet } from 'svelte';
  import { cn } from '#lib/utils/cn';

  let { class: className, children }: { class?: string; children?: Snippet } = $props();
</script>

<kbd
  class={cn(
    'inline-flex min-w-5 items-center justify-center rounded-sm border border-border bg-surface px-1',
    'font-sans text-xs text-fg-secondary',
    className
  )}
>
  {@render children?.()}
</kbd>
