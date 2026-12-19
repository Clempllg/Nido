<script lang="ts">
  import { type ModelFormat } from '#lib/api';
  import MlxSuggestions from './MlxSuggestions.svelte';
  import { network } from '#lib/stores/network.svelte';
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Compass, Sparkles } from '@lucide/svelte';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { errorMessage } from '#lib/i18n/errors';
  import { modelDetail } from '#lib/stores/modelDetail.svelte';
  import { recommendations } from '#lib/stores/recommendations.svelte';
  import { staggered } from '#lib/motion';
  import { EmptyState, Button, SegmentedControl } from '#lib/components/ui';
  import {
    GridSkeleton,
    HardwareCard,
    ModelGrid,
    OfflinePill,
    type GridEntry
  } from '#lib/components/marketplace';

  const formats = ['gguf', 'mlx'] as const;
  let format = $state<ModelFormat>('gguf');

  onMount(() => {
    void recommendations.load();
  });

  function entries(section: (typeof recommendations.sections)[number]): GridEntry[] {
    return section.items.map((item) => ({
      summary: item.summary,
      rating: { quant: item.quant, estimate: item.estimate }
    }));
  }
</script>

<div class="mx-auto flex max-w-5xl flex-col gap-6 p-4">
  <!-- A view switch, not an action: the segmented control, like every other filter. -->
  <SegmentedControl
    class="self-start"
    label={t('marketplace.recommended.format.label')}
    options={formats.map((value) => ({
      value,
      label: t(`marketplace.recommended.format.${value}`)
    }))}
    value={format}
    onValueChange={(v) => (format = v as ModelFormat)}
  />

  {#if format === 'gguf'}
    <div class="flex items-start gap-3">
      <div class="min-w-0 flex-1"><HardwareCard /></div>
      {#if network.offline || recommendations.stale}<OfflinePill />{/if}
    </div>
  {/if}

  {#if format === 'mlx'}
    <MlxSuggestions />
  {:else if recommendations.error}
    <div role="alert" class="flex flex-col items-start gap-3 rounded-lg bg-surface p-4">
      <p class="text-sm font-medium text-fg">{t('marketplace.recommended.error.title')}</p>
      <p class="text-sm text-fg-secondary">{errorMessage(recommendations.error)}</p>
      <Button onclick={() => recommendations.load(true)}>{t('common.retry')}</Button>
    </div>
  {:else if !recommendations.loaded}
    {#each [0, 1] as i (i)}
      <section class="flex flex-col gap-3">
        <div class="nido-shimmer h-5 w-48 rounded-md bg-surface"></div>
        <GridSkeleton count={3} />
      </section>
    {/each}
  {:else if recommendations.sections.length === 0}
    <EmptyState
      title={t('marketplace.recommended.empty.title')}
      description={t('marketplace.recommended.empty.description')}
    >
      {#snippet icon()}<Sparkles class="size-6" aria-hidden="true" />{/snippet}
      {#snippet action()}
        <a
          href={resolve('/marketplace/explore')}
          class="inline-flex h-(--control-h) items-center gap-2 rounded-md bg-accent px-3 text-sm font-medium text-accent-fg hover:bg-accent-hover"
        >
          <Compass class="size-4" aria-hidden="true" />
          {t('marketplace.recommended.explore')}
        </a>
      {/snippet}
    </EmptyState>
  {:else}
    {#each recommendations.sections as section, i (section.id)}
      <section in:staggered={{ index: i }} class="flex flex-col gap-3">
        <div>
          <h2 class="text-base font-semibold text-fg">
            {t(`marketplace.recommended.sections.${section.id}` as MessageKey)}
          </h2>
          <p class="text-sm text-fg-secondary">
            {t(`marketplace.recommended.descriptions.${section.id}` as MessageKey)}
          </p>
        </div>
        <ModelGrid
          entries={entries(section)}
          label={t(`marketplace.recommended.sections.${section.id}` as MessageKey)}
          onopen={(summary) => modelDetail.show(summary)}
        />
      </section>
    {/each}
  {/if}
</div>
