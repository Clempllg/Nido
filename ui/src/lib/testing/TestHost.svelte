<script lang="ts">
  import { Tooltip } from 'bits-ui';
  import type { Component } from 'svelte';

  let { component: Child }: { component: Component } = $props();
</script>

<Tooltip.Provider delayDuration={400}>
  <Child />
</Tooltip.Provider>
