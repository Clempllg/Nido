<script lang="ts">
  import { CircleAlert, CircleCheck, Info, X } from '@lucide/svelte';
  import { fadeSlide } from '#lib/motion';
  import { t } from '#lib/i18n/t';
  import { cn } from '#lib/utils/cn';
  import IconButton from './IconButton.svelte';

  interface Props {
    message: string;
    kind?: 'info' | 'success' | 'error';
    ondismiss?: () => void;
  }

  let { message, kind = 'info', ondismiss }: Props = $props();
</script>

<div
  role={kind === 'error' ? 'alert' : 'status'}
  in:fadeSlide={{ y: 12 }}
  out:fadeSlide={{ y: 12 }}
  class="pointer-events-auto flex max-w-sm items-start gap-3 rounded-lg border border-border bg-elevated p-3 text-sm text-fg shadow-md"
>
  <span
    class={cn(
      'mt-0.5 shrink-0',
      kind === 'error'
        ? 'text-poor-text'
        : kind === 'success'
          ? 'text-good-text'
          : 'text-accent-text'
    )}
  >
    {#if kind === 'error'}
      <CircleAlert class="size-4" aria-hidden="true" />
    {:else if kind === 'success'}
      <CircleCheck class="size-4" aria-hidden="true" />
    {:else}
      <Info class="size-4" aria-hidden="true" />
    {/if}
  </span>
  <p class="min-w-0 flex-1">{message}</p>
  <IconButton label={t('ui.dismiss')} size="sm" onclick={ondismiss}>
    <X class="size-3.5" aria-hidden="true" />
  </IconButton>
</div>
