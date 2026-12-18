<script lang="ts">
  import { ContextMenu } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { scaleFade } from '#lib/motion';
  import { cn } from '#lib/utils/cn';
  import type { MenuItem } from './Menu.svelte';

  interface Props {
    items: MenuItem[];
    children: Snippet;
  }

  let { items, children }: Props = $props();
</script>

<ContextMenu.Root>
  <ContextMenu.Trigger>
    {#snippet child({ props })}
      <div {...props}>{@render children()}</div>
    {/snippet}
  </ContextMenu.Trigger>
  <ContextMenu.Portal>
    <ContextMenu.Content forceMount>
      {#snippet child({ wrapperProps, props, open })}
        {#if open}
          <div {...wrapperProps} class="z-50">
            <div
              {...props}
              transition:scaleFade={{ start: 0.96, duration: 150, origin: 'top left' }}
              class="min-w-40 rounded-md border border-border bg-elevated p-1 shadow-md"
            >
              <!-- Keyed by position: labels can repeat (two models with the same name and quantization). -->
              {#each items as item, i (i)}
                <ContextMenu.Item
                  onSelect={item.onselect}
                  class={cn(
                    'flex h-(--control-h) items-center gap-2 rounded-sm px-2 text-sm data-highlighted:bg-accent-subtle',
                    item.danger ? 'text-poor-text' : 'text-fg'
                  )}
                >
                  {#if item.icon}<item.icon class="size-4" />{/if}
                  {item.label}
                </ContextMenu.Item>
              {/each}
            </div>
          </div>
        {/if}
      {/snippet}
    </ContextMenu.Content>
  </ContextMenu.Portal>
</ContextMenu.Root>
