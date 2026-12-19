<script lang="ts">
  import { network } from '#lib/stores/network.svelte';
  import { onMount } from 'svelte';
  import { SearchX, SlidersHorizontal } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { errorMessage } from '#lib/i18n/errors';
  import { explore } from '#lib/stores/explore.svelte';
  import { modelDetail } from '#lib/stores/modelDetail.svelte';
  import { inView } from '#lib/utils/inView';
  import { Button, EmptyState, Skeleton } from '#lib/components/ui';
  import {
    FiltersBar,
    GridSkeleton,
    ModelGrid,
    OfflinePill,
    type GridEntry
  } from '#lib/components/marketplace';

  onMount(() => {
    void explore.ensureLoaded();
  });

  // Cards rate themselves when scrolled into view; a filter or sort that depends on ratings
  // needs all of them, including cards that are currently hidden.
  $effect(() => {
    explore.requestNeededRatings();
  });

  const entries = $derived<GridEntry[]>(explore.visible.map((summary) => ({ summary })));
  const filtering = $derived(explore.size !== 'any' || explore.compat !== 'all');
</script>

<div class="mx-auto flex max-w-5xl flex-col gap-4 p-4">
  <div class="flex items-start gap-3">
    <div class="min-w-0 flex-1"><FiltersBar /></div>
    {#if network.offline || explore.stale}<OfflinePill />{/if}
  </div>
  <p class="text-xs text-fg-secondary">{t('rating.legend')}</p>

  {#if explore.error && !explore.loading}
    <div role="alert" class="flex flex-col items-start gap-3 rounded-lg bg-surface p-4">
      <p class="text-sm font-medium text-fg">{t('marketplace.explore.error.title')}</p>
      <p class="text-sm text-fg-secondary">{errorMessage(explore.error)}</p>
      <Button onclick={() => explore.search(true)}>{t('common.retry')}</Button>
    </div>
  {:else if explore.loading && explore.items.length === 0}
    <GridSkeleton count={9} />
  {:else if explore.loaded && explore.items.length === 0}
    <EmptyState
      title={t('marketplace.explore.empty.title')}
      description={t('marketplace.explore.empty.description')}
    >
      {#snippet icon()}<SearchX class="size-6" aria-hidden="true" />{/snippet}
    </EmptyState>
  {:else}
    {#if explore.needsRatings && explore.pendingRatings > 0}
      <p class="text-xs text-fg-secondary" role="status">
        {t('marketplace.explore.ratingMore', { count: explore.pendingRatings })}
      </p>
    {/if}

    {#if entries.length > 0}
      <ModelGrid
        {entries}
        label={t('marketplace.explore.resultsLabel')}
        onopen={(summary) => modelDetail.show(summary)}
      />
    {:else if filtering && explore.pendingRatings === 0 && !explore.nextCursor}
      <EmptyState
        title={t('marketplace.explore.emptyFiltered.title')}
        description={t('marketplace.explore.emptyFiltered.description')}
      >
        {#snippet icon()}<SlidersHorizontal class="size-6" aria-hidden="true" />{/snippet}
      </EmptyState>
    {/if}

    {#if explore.moreError}
      <div role="alert" class="flex items-center gap-3 rounded-lg bg-surface p-3 text-sm">
        <span class="text-fg-secondary">{errorMessage(explore.moreError)}</span>
        <Button size="sm" onclick={() => explore.loadMore()}>{t('common.retry')}</Button>
      </div>
    {:else if explore.nextCursor}
      <!-- Re-keyed after every page so the observer fires again while the sentinel stays visible. -->
      {#key explore.items.length}
        <div
          use:inView={{ onEnter: () => explore.loadMore(), rootMargin: '400px' }}
          class="h-px"
        ></div>
      {/key}
      {#if explore.loadingMore}
        <div aria-busy="true" class="flex flex-col gap-2">
          <Skeleton class="h-4 w-40" />
          <span class="sr-only">{t('marketplace.explore.loadingMore')}</span>
        </div>
      {/if}
    {:else if explore.items.length > 0}
      <p class="py-2 text-center text-xs text-fg-secondary">
        {t('marketplace.explore.endOfResults')}
      </p>
    {/if}
  {/if}
</div>
