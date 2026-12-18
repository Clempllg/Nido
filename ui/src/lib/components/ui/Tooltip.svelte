<script lang="ts">
  import { Tooltip } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { scaleFade } from '#lib/motion';

  interface Props {
    content: string;
    side?: 'top' | 'right' | 'bottom' | 'left';
    /** Renders the trigger; spread `props` onto the focusable element. */
    trigger: Snippet<[{ props: Record<string, unknown> }]>;
  }

  let { content, side = 'top', trigger }: Props = $props();
</script>

<Tooltip.Root ignoreNonKeyboardFocus>
  <Tooltip.Trigger>
    {#snippet child({ props })}
      {@render trigger({ props })}
    {/snippet}
  </Tooltip.Trigger>
  <Tooltip.Portal>
    <Tooltip.Content {side} sideOffset={6} forceMount>
      {#snippet child({ wrapperProps, props, open })}
        {#if open}
          <div {...wrapperProps}>
            <div
              {...props}
              transition:scaleFade={{ start: 0.94, duration: 150 }}
              class="z-50 rounded-sm bg-fg px-2 py-1 text-xs text-bg shadow-md"
            >
              {content}
            </div>
          </div>
        {/if}
      {/snippet}
    </Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>
