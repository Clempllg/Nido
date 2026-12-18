<script lang="ts">
  import { Popover } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { scaleFade } from '#lib/motion';
  import { cn } from '#lib/utils/cn';

  interface Props {
    open?: boolean;
    side?: 'top' | 'right' | 'bottom' | 'left';
    align?: 'start' | 'center' | 'end';
    trigger: Snippet<[{ props: Record<string, unknown> }]>;
    children: Snippet;
    /** Accessible name of the popover (it is a dialog for assistive technology). */
    label: string;
    class?: string;
  }

  let {
    open = $bindable(false),
    side = 'bottom',
    align = 'start',
    trigger,
    children,
    label,
    class: className
  }: Props = $props();
</script>

<Popover.Root bind:open>
  <Popover.Trigger>
    {#snippet child({ props })}
      {@render trigger({ props })}
    {/snippet}
  </Popover.Trigger>
  <Popover.Portal>
    <Popover.Content {side} {align} sideOffset={8} forceMount>
      {#snippet child({ wrapperProps, props, open: isOpen })}
        {#if isOpen}
          <div {...wrapperProps} class="z-50">
            <div
              {...props}
              aria-label={label}
              transition:scaleFade={{
                start: 0.96,
                origin: 'var(--bits-popover-content-transform-origin)'
              }}
              class={cn('rounded-lg border border-border bg-elevated p-3 shadow-md', className)}
            >
              {@render children()}
            </div>
          </div>
        {/if}
      {/snippet}
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>
