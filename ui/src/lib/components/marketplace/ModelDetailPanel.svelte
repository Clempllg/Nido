<script lang="ts">
  import { ExternalLink, Heart, Download as DownloadIcon, X } from '@lucide/svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { openExternal } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { errorMessage } from '#lib/i18n/errors';
  import { externalLinks, renderMarkdown } from '#lib/markdown/render';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { modelDetail } from '#lib/stores/modelDetail.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { formatContext, formatCount, percent } from '#lib/utils/format';
  import {
    Badge,
    Button,
    IconButton,
    ProgressBar,
    SegmentedControl,
    SlideOver,
    SlideOverTitle,
    Skeleton
  } from '../ui';
  import MemoryGauge from './MemoryGauge.svelte';
  import { network } from '#lib/stores/network.svelte';
  import OfflinePill from './OfflinePill.svelte';
  import VariantTable from './VariantTable.svelte';

  const summary = $derived(modelDetail.summary);
  const details = $derived(modelDetail.details);
  const selected = $derived(modelDetail.selected);
  const readmeHtml = $derived(
    details?.readmeMarkdown ? renderMarkdown(details.readmeMarkdown) : null
  );
  const contextOptions = $derived(
    modelDetail.contextOptions.map((value) => ({
      value: String(value),
      label: formatContext(value)
    }))
  );
  const huggingFaceUrl = $derived(summary ? `https://huggingface.co/${summary.repoId}` : '');

  const quant = $derived(modelDetail.selectedQuant);
  const installed = $derived(summary && quant ? models.isInstalled(summary.repoId, quant) : false);
  const job = $derived(summary ? downloads.forModel(summary.repoId, quant) : null);
  const jobState = $derived(job && job.state.kind !== 'completed' ? job.state : null);
  const needsAccess = $derived(!!summary?.gated && !downloads.hasToken);
  let starting = $state(false);

  async function startDownload() {
    if (!summary || !quant) return;
    starting = true;
    try {
      await downloads.start(summary.repoId, quant);
    } finally {
      starting = false;
    }
  }

  function openInChat() {
    modelDetail.close();
    void goto(resolve('/'));
  }
</script>

<SlideOver
  open={modelDetail.open}
  onOpenChange={(open) => !open && modelDetail.close()}
  title={summary ? undefined : t('marketplace.detail.label')}
  description={t('marketplace.detail.label')}
>
  {#if summary}
    <header class="flex shrink-0 flex-col gap-2 border-b border-border px-5 pt-5 pb-4">
      <div class="flex items-start gap-3">
        <div class="min-w-0 flex-1">
          <SlideOverTitle class="truncate text-lg font-semibold text-fg">
            {summary.name}
          </SlideOverTitle>
          <p class="text-sm text-fg-secondary">
            {t('marketplace.detail.by', { author: summary.author })}
          </p>
        </div>
        <IconButton label={t('marketplace.detail.close')} onclick={() => modelDetail.close()}>
          <X class="size-4" aria-hidden="true" />
        </IconButton>
      </div>
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-xs text-fg-secondary">
        {#if details && details.variants.length > 0}
          <section class="flex flex-col items-start gap-2" data-testid="download-action">
            {#if installed}
              <div class="flex items-center gap-2">
                <Button variant="primary" onclick={openInChat}>
                  {t('marketplace.detail.openInChat')}
                </Button>
                <Badge tone="good">{t('marketplace.detail.installed')}</Badge>
              </div>
            {:else if jobState && (jobState.kind === 'queued' || jobState.kind === 'downloading' || jobState.kind === 'verifying' || jobState.kind === 'paused')}
              {@const done =
                jobState.kind === 'downloading' || jobState.kind === 'paused'
                  ? percent(jobState.downloaded, jobState.total)
                  : null}
              <div class="flex w-full flex-col gap-2">
                <ProgressBar
                  value={jobState.kind === 'verifying' ? null : (done ?? 0)}
                  label={t('marketplace.detail.downloading', { quant: quant ?? '' })}
                />
                <div class="flex items-center gap-2 text-sm text-fg-secondary">
                  <span>
                    {#if jobState.kind === 'verifying'}
                      {t('marketplace.detail.verifying')}
                    {:else if jobState.kind === 'queued'}
                      {t('marketplace.detail.queued')}
                    {:else if jobState.kind === 'paused'}
                      {t('marketplace.detail.paused', { percent: Math.round(done ?? 0) })}
                    {:else}
                      {t('marketplace.detail.downloadingProgress', {
                        percent: Math.round(done ?? 0),
                        quant: quant ?? ''
                      })}
                    {/if}
                  </span>
                  {#if job && jobState.kind === 'paused'}
                    <Button size="sm" onclick={() => downloads.resume(job.id)}>
                      {t('downloads.resume')}
                    </Button>
                  {:else if job && jobState.kind !== 'verifying'}
                    <Button size="sm" onclick={() => downloads.pause(job.id)}>
                      {t('downloads.pause')}
                    </Button>
                  {/if}
                </div>
              </div>
            {:else if needsAccess}
              <Button variant="primary" onclick={() => openExternal(huggingFaceUrl)}>
                <ExternalLink class="size-4" aria-hidden="true" />
                {t('marketplace.detail.gatedAction')}
              </Button>
              <p class="text-xs text-fg-secondary">{t('marketplace.detail.gatedHint')}</p>
            {:else}
              {#if jobState?.kind === 'failed' && job}
                <p role="alert" class="text-sm text-poor-text">{errorMessage(jobState.error)}</p>
                <Button variant="primary" onclick={() => downloads.resume(job.id)}>
                  {t('downloads.retry')}
                </Button>
              {:else}
                <Button variant="primary" disabled={!selected || starting} onclick={startDownload}>
                  <DownloadIcon class="size-4" aria-hidden="true" />
                  {selected
                    ? t('marketplace.detail.downloadQuant', { quant: selected.quant })
                    : t('marketplace.detail.download')}
                </Button>
              {/if}
              {#if summary.gated}
                <p class="text-xs text-fg-secondary">{t('marketplace.detail.gatedWithToken')}</p>
              {/if}
            {/if}
          </section>
        {/if}
        <span class="inline-flex items-center gap-1">
          <DownloadIcon class="size-3" aria-hidden="true" />
          {t('marketplace.detail.downloads', { count: formatCount(summary.downloads) })}
        </span>
        <span class="inline-flex items-center gap-1">
          <Heart class="size-3" aria-hidden="true" />
          {t('marketplace.detail.likes', { count: formatCount(summary.likes) })}
        </span>
        {#if details?.license}
          <span>{t('marketplace.detail.license', { license: details.license })}</span>
        {/if}
        {#if summary.gated}<Badge tone="fair">{t('marketplace.detail.gated')}</Badge>{/if}
        {#if network.offline || modelDetail.stale}<OfflinePill />{/if}
      </div>
    </header>

    <div class="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-5 py-4" data-selectable>
      {#if modelDetail.error}
        <div role="alert" class="flex flex-col items-start gap-3 rounded-md bg-surface p-4">
          <p class="text-sm text-fg">
            {t('marketplace.detail.loadError')}
            {errorMessage(modelDetail.error)}
          </p>
          <Button onclick={() => modelDetail.retry()}>{t('common.retry')}</Button>
        </div>
      {:else}
        <section class="flex flex-col gap-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <h3 class="text-sm font-semibold text-fg" id="detail-context">
              {t('marketplace.detail.context')}
            </h3>
            <SegmentedControl
              label={t('marketplace.detail.context')}
              options={contextOptions}
              value={String(modelDetail.contextLength)}
              onValueChange={(v) => modelDetail.setContextLength(Number(v))}
            />
          </div>
          {#if selected}
            <MemoryGauge estimate={selected.estimate} />
            {#if selected.estimate.isApproximate}
              <p class="text-xs text-fg-secondary">{t('marketplace.detail.approximate')}</p>
            {/if}
          {:else if modelDetail.loading || modelDetail.estimating}
            <Skeleton class="h-10 w-full" />
          {/if}
          {#if modelDetail.estimateError}
            <p role="alert" class="text-xs text-poor-text">
              {t('marketplace.detail.estimateError')}
              {errorMessage(modelDetail.estimateError)}
            </p>
          {/if}
        </section>

        <section class="flex flex-col gap-2">
          <h3 class="text-sm font-semibold text-fg">{t('marketplace.detail.variants')}</h3>
          {#if details}
            {#if details.variants.length === 0}
              <p class="text-sm text-fg-secondary">{t('marketplace.detail.noVariants')}</p>
            {:else}
              <VariantTable
                variants={details.variants}
                estimates={modelDetail.estimates}
                selected={modelDetail.selectedQuant}
                busy={modelDetail.estimating}
                onselect={(quant) => modelDetail.select(quant)}
              />
            {/if}
          {:else}
            <div class="flex flex-col gap-2" aria-busy="true">
              {#each [0, 1, 2, 3] as i (i)}<Skeleton class="h-9 w-full" />{/each}
              <span class="sr-only">{t('common.loading')}</span>
            </div>
          {/if}
        </section>

        <section class="flex flex-col items-start gap-2">
          <Button variant="secondary" onclick={() => openExternal(huggingFaceUrl)}>
            <ExternalLink class="size-4" aria-hidden="true" />
            {t('marketplace.detail.openOnHuggingFace')}
          </Button>
        </section>

        <section class="flex flex-col gap-2">
          <h3 class="text-sm font-semibold text-fg">{t('marketplace.detail.readme')}</h3>
          {#if modelDetail.loading && !details}
            <Skeleton class="h-24 w-full" />
          {:else if readmeHtml}
            <!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitized by DOMPurify in renderMarkdown -->
            <div class="nido-markdown" use:externalLinks>{@html readmeHtml}</div>
          {:else}
            <p class="text-sm text-fg-secondary">{t('marketplace.detail.noReadme')}</p>
          {/if}
        </section>
      {/if}
    </div>
  {/if}
</SlideOver>
