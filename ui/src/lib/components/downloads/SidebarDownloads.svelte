<script lang="ts">
  import { Download } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { Popover } from '../ui';
  import DownloadsPanel from './DownloadsPanel.svelte';

  let open = $state(false);
</script>

<Popover bind:open side="right" align="start" label={t('downloads.popover.label')} class="w-80 p-0">
  {#snippet trigger({ props })}
    <button
      type="button"
      {...props}
      class="relative flex w-full items-center gap-2 rounded-md px-2 py-(--row-py) text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
    >
      <Download class="size-4 shrink-0" aria-hidden="true" />
      <span class="min-w-0 flex-1 truncate text-left">
        {t('sidebar.downloads', { count: downloads.activeCount })}
      </span>
    </button>
  {/snippet}

  <DownloadsPanel listClass="max-h-52" />
</Popover>
