<script lang="ts">
  import { Search, X } from '@lucide/svelte';
  import { t, type MessageKey } from '#lib/i18n/t';
  import {
    explore,
    exploreSorts,
    taskFilters,
    type ExploreSort,
    type TaskFilter
  } from '#lib/stores/explore.svelte';
  import {
    compatFilters,
    sizeFilters,
    type CompatFilter,
    type SizeFilter
  } from '#lib/utils/modelFilters';
  import { IconButton, SegmentedControl, Select } from '../ui';

  const sizeOptions = $derived(
    sizeFilters.map((v) => ({ value: v, label: t(`marketplace.explore.size.${v}` as MessageKey) }))
  );
  const taskOptions = $derived(
    taskFilters.map((v) => ({ value: v, label: t(`marketplace.explore.task.${v}` as MessageKey) }))
  );
  const compatOptions = $derived(
    compatFilters.map((v) => ({
      value: v,
      label: t(`marketplace.explore.compat.${v}` as MessageKey)
    }))
  );
  const sortOptions = $derived(
    exploreSorts.map((v) => ({ value: v, label: t(`marketplace.explore.sort.${v}` as MessageKey) }))
  );
</script>

<div class="flex flex-col gap-3">
  <div class="relative">
    <Search
      class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-fg-secondary"
      aria-hidden="true"
    />
    <input
      type="search"
      value={explore.query}
      oninput={(e) => explore.setQuery(e.currentTarget.value)}
      onkeydown={(e) => e.key === 'Enter' && void explore.search()}
      aria-label={t('marketplace.explore.searchLabel')}
      placeholder={t('marketplace.explore.searchPlaceholder')}
      autocomplete="off"
      spellcheck="false"
      class="h-9 w-full rounded-md border border-border bg-surface pr-9 pl-9 text-sm text-fg placeholder:text-fg-secondary focus:border-border-strong [&::-webkit-search-cancel-button]:hidden nido-bare-focus"
    />
    {#if explore.query}
      <IconButton
        label={t('marketplace.explore.clearSearch')}
        size="sm"
        class="absolute top-1/2 right-1.5 -translate-y-1/2"
        onclick={() => {
          explore.setQuery('');
        }}
      >
        <X class="size-3.5" aria-hidden="true" />
      </IconButton>
    {/if}
  </div>

  <div
    role="group"
    aria-label={t('marketplace.explore.filtersLabel')}
    class="flex flex-wrap items-center gap-2"
  >
    <Select
      label={t('marketplace.explore.size.label')}
      options={sizeOptions}
      value={explore.size}
      onValueChange={(v) => (explore.size = v as SizeFilter)}
      class="min-w-32"
    />
    <Select
      label={t('marketplace.explore.task.label')}
      options={taskOptions}
      value={explore.task}
      onValueChange={(v) => explore.setTask(v as TaskFilter)}
      class="min-w-36"
    />
    <SegmentedControl
      label={t('marketplace.explore.compat.label')}
      options={compatOptions}
      value={explore.compat}
      onValueChange={(v) => (explore.compat = v as CompatFilter)}
    />
    <div class="ml-auto">
      <Select
        label={t('marketplace.explore.sort.label')}
        options={sortOptions}
        value={explore.sort}
        onValueChange={(v) => explore.setSort(v as ExploreSort)}
        class="min-w-40"
      />
    </div>
  </div>
</div>
