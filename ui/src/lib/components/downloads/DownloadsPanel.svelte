<script lang="ts">
  import { cn } from '#lib/utils/cn';
  import { t } from '#lib/i18n/t';
  import { downloads } from '#lib/stores/downloads.svelte';
  import DownloadRow from './DownloadRow.svelte';

  interface Props {
    /** Tailwind max-height class for the list; keep it short when the panel grows upward. */
    listClass?: string;
  }

  let { listClass = 'max-h-96' }: Props = $props();
</script>

<div class="flex flex-col">
  <h2 class="border-b border-border px-3 py-2.5 text-sm font-semibold text-fg">
    {t('downloads.popover.title')}
  </h2>
  {#if downloads.list.length === 0}
    <p class="px-3 py-6 text-center text-sm text-fg-secondary">{t('downloads.popover.empty')}</p>
  {:else}
    <ul
      aria-label={t('downloads.popover.listLabel')}
      class={cn('divide-y divide-border overflow-y-auto', listClass)}
    >
      {#each downloads.list as job (job.id)}
        <DownloadRow {job} />
      {/each}
    </ul>
  {/if}
</div>
