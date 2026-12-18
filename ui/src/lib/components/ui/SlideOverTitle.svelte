<script lang="ts">
  import { Dialog } from 'bits-ui';
  import type { Snippet } from 'svelte';

  let { class: className, children }: { class?: string; children: Snippet } = $props();
</script>

<!-- The visible heading of a SlideOver; it also names the dialog for assistive technology. -->
<Dialog.Title class={className}>{@render children()}</Dialog.Title>
