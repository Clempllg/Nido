<script lang="ts">
  import { Check, Pause, Play, RotateCw, X } from '@lucide/svelte';
  import type { DownloadJob } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { t } from '#lib/i18n/t';
  import { downloads, downloadName } from '#lib/stores/downloads.svelte';
  import {
    formatBytes,
    formatDuration,
    formatRate,
    percent,
    remainingSeconds
  } from '#lib/utils/format';
  import { Badge, IconButton, ProgressBar } from '../ui';

  interface Props {
    job: DownloadJob;
  }

  let { job }: Props = $props();

  const state = $derived(job.state);
  const name = $derived(downloadName(job));
  const bytes = $derived(
    state.kind === 'downloading' || state.kind === 'paused'
      ? { done: state.downloaded, total: state.total }
      : null
  );
  const progress = $derived(
    state.kind === 'verifying'
      ? null
      : bytes
        ? percent(bytes.done, bytes.total)
        : state.kind === 'queued'
          ? 0
          : 100
  );
  const showBar = $derived(
    state.kind === 'downloading' ||
      state.kind === 'paused' ||
      state.kind === 'verifying' ||
      state.kind === 'queued'
  );
  const eta = $derived(
    state.kind === 'downloading'
      ? formatDuration(remainingSeconds(state.downloaded, state.total, state.bytesPerSecond))
      : null
  );
  const sizes = $derived(
    bytes
      ? t('downloads.progress', { done: formatBytes(bytes.done), total: formatBytes(bytes.total) })
      : ''
  );
</script>

<li class="flex flex-col gap-1.5 px-3 py-3" data-state={state.kind}>
  <div class="flex items-center gap-2">
    <div class="flex min-w-0 flex-1 items-center gap-2">
      <p class="truncate text-sm font-medium text-fg" title={job.repoId}>{name}</p>
      <Badge>{job.quant}</Badge>
    </div>
    {#if state.kind === 'downloading' || state.kind === 'queued'}
      <IconButton label={t('downloads.pause')} size="sm" onclick={() => downloads.pause(job.id)}>
        <Pause class="size-4" aria-hidden="true" />
      </IconButton>
    {:else if state.kind === 'paused'}
      <IconButton label={t('downloads.resume')} size="sm" onclick={() => downloads.resume(job.id)}>
        <Play class="size-4" aria-hidden="true" />
      </IconButton>
    {:else if state.kind === 'failed'}
      <IconButton label={t('downloads.retry')} size="sm" onclick={() => downloads.resume(job.id)}>
        <RotateCw class="size-4" aria-hidden="true" />
      </IconButton>
    {/if}
    {#if state.kind === 'completed'}
      <IconButton label={t('downloads.dismiss')} size="sm" onclick={() => downloads.cancel(job.id)}>
        <X class="size-4" aria-hidden="true" />
      </IconButton>
    {:else if state.kind !== 'verifying'}
      <IconButton label={t('downloads.cancel')} size="sm" onclick={() => downloads.cancel(job.id)}>
        <X class="size-4" aria-hidden="true" />
      </IconButton>
    {/if}
  </div>

  {#if showBar}
    <ProgressBar value={progress} label={t('downloads.progressLabel', { name })} />
  {/if}

  <p class="flex flex-wrap items-center gap-x-2 text-xs text-fg-secondary tabular-nums">
    {#if state.kind === 'downloading'}
      <span>{sizes}</span>
      {#if state.bytesPerSecond > 0}<span>{formatRate(state.bytesPerSecond)}</span>{/if}
      {#if eta}<span>{t('downloads.eta', { time: eta })}</span>{/if}
    {:else if state.kind === 'paused'}
      <span>{t('downloads.state.paused')} · {sizes}</span>
    {:else if state.kind === 'queued'}
      <span>{t('downloads.state.queued')}</span>
    {:else if state.kind === 'verifying'}
      <span>{t('downloads.state.verifying')}</span>
    {:else if state.kind === 'completed'}
      <span class="inline-flex items-center gap-1 text-good-text">
        <Check class="size-3" aria-hidden="true" />
        {t('downloads.state.installed')}
      </span>
    {:else if state.kind === 'failed'}
      <span role="alert" class="text-poor-text">{errorMessage(state.error)}</span>
    {:else}
      <span>{t('downloads.state.cancelled')}</span>
    {/if}
  </p>
</li>
