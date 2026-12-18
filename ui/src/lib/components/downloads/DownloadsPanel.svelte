<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { downloads } from '#lib/stores/downloads.svelte';
  import DownloadRow from './DownloadRow.svelte';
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
      class="max-h-96 divide-y divide-border overflow-y-auto"
    >
      {#each downloads.list as job (job.id)}
        <DownloadRow {job} />
      {/each}
    </ul>
  {/if}
</div>
