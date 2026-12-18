<script lang="ts">
  import { Download } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { Popover } from '../ui';
  import DownloadsPanel from './DownloadsPanel.svelte';

  interface Props {
    open?: boolean;
  }

  let { open = $bindable(false) }: Props = $props();
</script>

<Popover bind:open align="end" label={t('downloads.popover.label')} class="w-96 p-0">
  {#snippet trigger({ props })}
    <button
      type="button"
      {...props}
      aria-label={downloads.activeCount > 0
        ? t('downloads.badge', { count: downloads.activeCount })
        : t('downloads.popover.label')}
      class="relative inline-flex size-(--control-h) shrink-0 items-center justify-center rounded-md text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
    >
      <Download class="size-4" aria-hidden="true" />
      {#if downloads.activeCount > 0}
        <span
          aria-hidden="true"
          class="absolute -top-0.5 -right-0.5 flex min-w-4 items-center justify-center rounded-full bg-accent px-1 text-[0.6875rem] leading-4 font-semibold text-accent-fg"
        >
          {downloads.activeCount}
        </span>
      {/if}
    </button>
  {/snippet}

  <DownloadsPanel />
</Popover>
