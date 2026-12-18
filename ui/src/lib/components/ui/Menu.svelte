<script module lang="ts">
  import type { Component } from 'svelte';

  export interface MenuItem {
    label: string;
    icon?: Component<{ class?: string }>;
    danger?: boolean;
    disabled?: boolean;
    onselect: () => void;
  }
</script>

<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { scaleFade } from '#lib/motion';
  import { cn } from '#lib/utils/cn';

  interface Props {
    items: MenuItem[];
    trigger: Snippet<[{ props: Record<string, unknown> }]>;
    align?: 'start' | 'center' | 'end';
  }

  let { items, trigger, align = 'end' }: Props = $props();
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      {@render trigger({ props })}
    {/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content {align} sideOffset={6} forceMount>
      {#snippet child({ wrapperProps, props, open })}
        {#if open}
          <div {...wrapperProps} class="z-50">
            <div
              {...props}
              transition:scaleFade={{ start: 0.96, duration: 150, origin: 'top' }}
              class="min-w-40 rounded-md border border-border bg-elevated p-1 shadow-md"
            >
              <!-- Keyed by position: labels can repeat (two models with the same name and quantization). -->
              {#each items as item, i (i)}
                <DropdownMenu.Item
                  onSelect={item.onselect}
                  disabled={item.disabled}
                  class={cn(
                    'flex h-(--control-h) items-center gap-2 rounded-sm px-2 text-sm data-highlighted:bg-accent-subtle data-disabled:opacity-50',
                    item.danger ? 'text-poor-text' : 'text-fg'
                  )}
                >
                  {#if item.icon}<item.icon class="size-4" />{/if}
                  {item.label}
                </DropdownMenu.Item>
              {/each}
            </div>
          </div>
        {/if}
      {/snippet}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
