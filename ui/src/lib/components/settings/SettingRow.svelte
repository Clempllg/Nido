<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    hint?: string;
    children: Snippet;
  }

  let { label, hint, children }: Props = $props();
</script>

<div class="flex items-center justify-between gap-6 border-b border-border py-3 last:border-b-0">
  <div class="min-w-0">
    <p class="text-sm font-medium text-fg">{label}</p>
    {#if hint}<p class="mt-0.5 text-xs text-fg-secondary">{hint}</p>{/if}
  </div>
  <div class="shrink-0">{@render children()}</div>
</div>
