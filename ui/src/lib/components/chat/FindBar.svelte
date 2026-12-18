<script lang="ts">
  import { ChevronDown, ChevronUp, X } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { search } from '#lib/stores/search.svelte';
  import { IconButton } from '../ui';

  const total = $derived(search.matches.length);
</script>

<!-- Steps through the matches of the sidebar search inside the open chat (Cmd+F). -->
<div
  role="group"
  aria-label={t('chat.find.label')}
  class="mx-auto mt-2 flex w-full max-w-[760px] items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1"
>
  <p role="status" aria-live="polite" class="min-w-0 flex-1 truncate text-sm text-fg-secondary">
    {#if total > 0}
      {t('chat.find.count', { current: search.active + 1, total })}
    {:else}
      {t('chat.find.none')}
    {/if}
  </p>
  <IconButton
    label={t('chat.find.previous')}
    size="sm"
    disabled={total === 0}
    onclick={() => search.previous()}
  >
    <ChevronUp class="size-4" aria-hidden="true" />
  </IconButton>
  <IconButton
    label={t('chat.find.next')}
    size="sm"
    disabled={total === 0}
    onclick={() => search.next()}
  >
    <ChevronDown class="size-4" aria-hidden="true" />
  </IconButton>
  <IconButton label={t('chat.find.close')} size="sm" onclick={() => search.close()}>
    <X class="size-4" aria-hidden="true" />
  </IconButton>
</div>
