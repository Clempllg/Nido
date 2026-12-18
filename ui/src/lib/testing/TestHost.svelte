<script lang="ts">
  import { Tooltip } from 'bits-ui';
  import type { Component } from 'svelte';

  interface Props {
    component: Component<never> | Component<Record<string, unknown>>;
    /** Props forwarded to the component (not named `props`: testing-library reserves that). */
    childProps?: Record<string, unknown>;
  }

  let { component, childProps = {} }: Props = $props();
  const Child = $derived(component as Component<Record<string, unknown>>);
</script>

<Tooltip.Provider delayDuration={400}>
  <Child {...childProps} />
</Tooltip.Provider>
