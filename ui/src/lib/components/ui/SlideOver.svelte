<script lang="ts">
  import { Dialog } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { fadeSlide, slidePanel } from '#lib/motion';
  import { cn } from '#lib/utils/cn';

  interface Props {
    open?: boolean;
    /** Accessible name of the panel, used when no `SlideOverTitle` is rendered inside. */
    title?: string;
    description?: string;
    children: Snippet;
    class?: string;
    onOpenChange?: (open: boolean) => void;
  }

  let {
    open = $bindable(false),
    title,
    description,
    children,
    class: className,
    onOpenChange
  }: Props = $props();
</script>

<!-- A panel that slides in from the right over a dimmed backdrop (SPEC 6.7). -->
<Dialog.Root bind:open {onOpenChange}>
  <Dialog.Portal>
    <Dialog.Overlay forceMount>
      {#snippet child({ props, open: isOpen })}
        {#if isOpen}
          <div
            {...props}
            transition:fadeSlide={{ y: 0 }}
            class="fixed inset-0 z-40 bg-overlay backdrop-blur-sm"
          ></div>
        {/if}
      {/snippet}
    </Dialog.Overlay>
    <Dialog.Content forceMount>
      {#snippet child({ props, open: isOpen })}
        {#if isOpen}
          <div
            {...props}
            transition:slidePanel={{ side: 'right' }}
            class={cn(
              'fixed inset-y-0 right-0 z-50 flex w-140 max-w-full flex-col overflow-hidden',
              'border-l border-border bg-bg text-fg shadow-lg',
              className
            )}
          >
            {#if title}<Dialog.Title class="sr-only">{title}</Dialog.Title>{/if}
            {#if description}
              <Dialog.Description class="sr-only">{description}</Dialog.Description>
            {/if}
            {@render children()}
          </div>
        {/if}
      {/snippet}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
