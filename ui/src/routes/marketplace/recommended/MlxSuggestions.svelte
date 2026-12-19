<script lang="ts">
  import { onMount } from 'svelte';
  import {
    openExternal,
    searchModels,
    type AppError,
    type ModelSummary,
    type Page
  } from '#lib/api';
  import { Badge, Button, EmptyState } from '#lib/components/ui';
  import { GridSkeleton, OfflinePill } from '#lib/components/marketplace';
  import { errorMessage } from '#lib/i18n/errors';
  import { t } from '#lib/i18n/t';
  import { network } from '#lib/stores/network.svelte';

  let page = $state<Page<ModelSummary> | null>(null);
  let error = $state<AppError | null>(null);

  async function load() {
    error = null;
    try {
      page = await searchModels({ format: 'mlx', task: 'text-generation', limit: 6 });
    } catch (reason) {
      error = reason as AppError;
    }
  }

  onMount(() => {
    void load();
  });

  function repoUrl(repoId: string): string {
    return `https://huggingface.co/${repoId.split('/').map(encodeURIComponent).join('/')}`;
  }
</script>

<section class="flex flex-col gap-3" aria-labelledby="mlx-suggestions">
  <div class="flex items-start justify-between gap-3">
    <div>
      <h2 id="mlx-suggestions" class="text-base font-semibold text-fg">
        {t('marketplace.recommended.mlx.title')}
      </h2>
      <p class="text-sm text-fg-secondary">{t('marketplace.recommended.mlx.description')}</p>
    </div>
    {#if network.offline || page?.stale}<OfflinePill />{/if}
  </div>

  {#if error}
    <div role="alert" class="flex flex-col items-start gap-3 rounded-lg bg-surface p-4">
      <p class="text-sm font-medium text-fg">{t('marketplace.recommended.error.title')}</p>
      <p class="text-sm text-fg-secondary">{errorMessage(error)}</p>
      <Button onclick={load}>{t('common.retry')}</Button>
    </div>
  {:else if !page}
    <GridSkeleton count={6} />
  {:else if page.items.length === 0}
    <EmptyState title={t('marketplace.recommended.mlx.empty')} />
  {:else}
    <ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
      {#each page.items as model (model.repoId)}
        <li class="flex flex-col items-start gap-3 rounded-lg border border-border bg-surface p-4">
          <div class="w-full">
            <h3 class="break-words text-sm font-semibold text-fg">{model.name}</h3>
            <p class="break-words text-sm text-fg-secondary">{model.author}</p>
            {#if model.sizeLabel}
              <p class="text-sm text-fg-secondary">
                {t('marketplace.recommended.mlx.parameters', { count: model.sizeLabel })}
              </p>
            {/if}
          </div>
          <!-- Nido cannot rate MLX models for this Mac: say so where the rating would be. -->
          <span title={t('marketplace.recommended.mlx.notRatedHint')}>
            <Badge>{t('marketplace.recommended.mlx.notRated')}</Badge>
          </span>
          <button
            type="button"
            aria-label={t('marketplace.recommended.mlx.openModel', { model: model.repoId })}
            class="mt-auto inline-flex h-(--control-h) items-center rounded-md px-2 text-sm font-medium text-accent-text hover:underline"
            onclick={() => openExternal(repoUrl(model.repoId))}
          >
            {t('marketplace.recommended.mlx.open')}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>
