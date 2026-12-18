<script lang="ts">
  import type { Snippet } from 'svelte';
  import { cn } from '#lib/utils/cn';

  let { class: className, children }: { class?: string; children?: Snippet } = $props();
</script>

<!-- Dragging the window by this strip works only in the native app (Tauri). -->
<div data-tauri-drag-region class={cn('flex h-13 shrink-0 items-center', className)}>
  {@render children?.()}
</div>
