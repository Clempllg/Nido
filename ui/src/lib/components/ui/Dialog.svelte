<script lang="ts">
  import { Dialog } from 'bits-ui';
  import { X } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import { fadeSlide, scaleFade } from '#lib/motion';
  import { t } from '#lib/i18n/t';
  import { cn } from '#lib/utils/cn';
  import IconButton from './IconButton.svelte';

  interface Props {
    open?: boolean;
    title: string;
    description?: string;
    /** Hides the title visually (it stays available to screen readers). */
    hideTitle?: boolean;
    hideClose?: boolean;
    children: Snippet;
    class?: string;
    onOpenChange?: (open: boolean) => void;
  }

  let {
    open = $bindable(false),
    title,
    description,
    hideTitle = false,
    hideClose = false,
    children,
    class: className,
    onOpenChange
  }: Props = $props();
</script>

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
          <div class="pointer-events-none fixed inset-0 z-50 flex items-center justify-center p-6">
            <div
              {...props}
              transition:scaleFade={{ start: 0.96 }}
              class={cn(
                'pointer-events-auto relative flex max-h-full max-w-full flex-col overflow-hidden rounded-xl',
                'border border-border bg-bg text-fg shadow-lg',
                className
              )}
            >
              <Dialog.Title class={hideTitle ? 'sr-only' : 'px-6 pt-5 text-lg font-semibold'}>
                {title}
              </Dialog.Title>
              {#if description}
                <Dialog.Description class="sr-only">{description}</Dialog.Description>
              {/if}
              {@render children()}
              {#if !hideClose}
                <Dialog.Close>
                  {#snippet child({ props: closeProps })}
                    <IconButton
                      {...closeProps}
                      label={t('common.close')}
                      size="sm"
                      class="absolute top-3 right-3"
                    >
                      <X class="size-4" aria-hidden="true" />
                    </IconButton>
                  {/snippet}
                </Dialog.Close>
              {/if}
            </div>
          </div>
        {/if}
      {/snippet}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
