<script lang="ts">
  import { cn } from '#lib/utils/cn';

  let { class: className }: { class?: string } = $props();
</script>

<div class={cn('nido-shimmer rounded-md bg-surface', className)} aria-hidden="true"></div>
