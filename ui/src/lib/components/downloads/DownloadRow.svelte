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
  import { Badge, ConfirmDialog, IconButton, ProgressBar } from '../ui';

  interface Props {
    job: DownloadJob;
  }

  let { job }: Props = $props();

  const status = $derived(job.state);
  const name = $derived(downloadName(job));
  const bytes = $derived(
    status.kind === 'downloading' || status.kind === 'paused'
      ? { done: status.downloaded, total: status.total }
      : null
  );
  const progress = $derived(
    status.kind === 'verifying'
      ? null
      : bytes
        ? percent(bytes.done, bytes.total)
        : status.kind === 'queued'
          ? 0
          : 100
  );
  const showBar = $derived(
    status.kind === 'downloading' ||
      status.kind === 'paused' ||
      status.kind === 'verifying' ||
      status.kind === 'queued'
  );
  // Cancelling deletes the part already downloaded: ask once there is something to lose.
  let confirmingCancel = $state(false);
  const hasProgress = $derived(bytes !== null && bytes.done > 0);
  function cancel() {
    if (hasProgress) confirmingCancel = true;
    else void downloads.cancel(job.id);
  }
  const eta = $derived(
    status.kind === 'downloading'
      ? formatDuration(remainingSeconds(status.downloaded, status.total, status.bytesPerSecond))
      : null
  );
  const sizes = $derived(
    bytes
      ? t('downloads.progress', { done: formatBytes(bytes.done), total: formatBytes(bytes.total) })
      : ''
  );
</script>

<li class="flex flex-col gap-1.5 px-3 py-3" data-state={status.kind}>
  <div class="flex items-center gap-2">
    <div class="flex min-w-0 flex-1 items-center gap-2">
      <p class="truncate text-sm font-medium text-fg" title={job.repoId}>{name}</p>
      <Badge>{job.quant}</Badge>
    </div>
    {#if status.kind === 'downloading' || status.kind === 'queued'}
      <IconButton label={t('downloads.pause')} size="sm" onclick={() => downloads.pause(job.id)}>
        <Pause class="size-4" aria-hidden="true" />
      </IconButton>
    {:else if status.kind === 'paused'}
      <IconButton label={t('downloads.resume')} size="sm" onclick={() => downloads.resume(job.id)}>
        <Play class="size-4" aria-hidden="true" />
      </IconButton>
    {:else if status.kind === 'failed'}
      <IconButton label={t('downloads.retry')} size="sm" onclick={() => downloads.resume(job.id)}>
        <RotateCw class="size-4" aria-hidden="true" />
      </IconButton>
    {/if}
    {#if status.kind === 'completed'}
      <IconButton label={t('downloads.dismiss')} size="sm" onclick={() => downloads.cancel(job.id)}>
        <X class="size-4" aria-hidden="true" />
      </IconButton>
    {:else if status.kind !== 'verifying'}
      <IconButton label={t('downloads.cancel')} size="sm" onclick={cancel}>
        <X class="size-4" aria-hidden="true" />
      </IconButton>
    {/if}
  </div>

  {#if showBar}
    <ProgressBar value={progress} label={t('downloads.progressLabel', { name })} />
  {/if}

  <p class="flex flex-wrap items-center gap-x-2 text-xs text-fg-secondary tabular-nums">
    {#if status.kind === 'downloading'}
      <span>{sizes}</span>
      {#if status.bytesPerSecond > 0}<span>{formatRate(status.bytesPerSecond)}</span>{/if}
      {#if eta}<span>{t('downloads.eta', { time: eta })}</span>{/if}
    {:else if status.kind === 'paused'}
      <span>{t('downloads.state.paused')} · {sizes}</span>
    {:else if status.kind === 'queued'}
      <span>{t('downloads.state.queued')}</span>
    {:else if status.kind === 'verifying'}
      <span>{t('downloads.state.verifying')}</span>
    {:else if status.kind === 'completed'}
      <span class="inline-flex items-center gap-1 text-good-text">
        <Check class="size-3" aria-hidden="true" />
        {t('downloads.state.installed')}
      </span>
    {:else if status.kind === 'failed'}
      <span role="alert" class="text-poor-text">{errorMessage(status.error)}</span>
    {:else}
      <span>{t('downloads.state.cancelled')}</span>
    {/if}
  </p>
</li>

<ConfirmDialog
  open={confirmingCancel}
  title={t('downloads.cancelConfirm.title', { name })}
  description={t('downloads.cancelConfirm.description', { size: formatBytes(bytes?.done ?? 0) })}
  confirmLabel={t('downloads.cancelConfirm.confirm')}
  destructive
  onconfirm={() => {
    confirmingCancel = false;
    void downloads.cancel(job.id);
  }}
  oncancel={() => (confirmingCancel = false)}
/>
