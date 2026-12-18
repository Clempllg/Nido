<script lang="ts">
  import { Download } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { Popover } from '../ui';
  import DownloadRow from './DownloadRow.svelte';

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

  <div class="flex flex-col">
    <h2 class="border-b border-border px-3 py-2.5 text-sm font-semibold text-fg">
      {t('downloads.popover.title')}
    </h2>
    {#if downloads.list.length === 0}
      <p class="px-3 py-6 text-center text-sm text-fg-secondary">{t('downloads.popover.empty')}</p>
    {:else}
      <ul
        aria-label={t('downloads.popover.listLabel')}
        class="max-h-96 divide-y divide-border overflow-y-auto"
      >
        {#each downloads.list as job (job.id)}
          <DownloadRow {job} />
        {/each}
      </ul>
    {/if}
  </div>
</Popover>
