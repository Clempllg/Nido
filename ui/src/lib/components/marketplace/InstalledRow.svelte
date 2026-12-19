<script lang="ts">
  import { FolderOpen, MessageSquare, Trash2 } from '@lucide/svelte';
  import type { InstalledModel } from '#lib/api';
  import { platformText } from '#lib/i18n/platform';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { appear } from '#lib/motion';
  import { formatBytes, formatRelativeTime } from '#lib/utils/format';
  import { quantQuality } from '#lib/utils/quant';
  import { Badge, Button, IconButton } from '../ui';
  import RatingBadge from './RatingBadge.svelte';

  interface Props {
    model: InstalledModel;
    index?: number;
    /** True while the model is loaded in the runtime: it cannot be deleted. */
    loaded?: boolean;
    /** Checked for a batch delete. */
    checked?: boolean;
    oncheck?: (model: InstalledModel, checked: boolean) => void;
    onchat: (model: InstalledModel) => void;
    onreveal: (model: InstalledModel) => void;
    ondelete: (model: InstalledModel) => void;
  }

  let {
    model,
    index = 0,
    loaded = false,
    checked = false,
    oncheck,
    onchat,
    onreveal,
    ondelete
  }: Props = $props();

  const imported = $derived(model.source !== 'nido');
  const sourceName = $derived(t(`settings.providers.sources.${model.source}` as MessageKey));
  const lastUsed = $derived.by(() => {
    if (model.lastUsedAt === null) return t('marketplace.installed.never');
    const when = formatRelativeTime(model.lastUsedAt) ?? t('marketplace.installed.justNow');
    return t('marketplace.installed.usedAt', { time: when });
  });
  const quality = $derived(quantQuality(model.quant));
</script>

<li
  use:appear={{ index }}
  class="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-lg border border-border bg-surface px-4 py-3"
>
  {#if oncheck}
    <input
      type="checkbox"
      class="size-4 accent-accent"
      {checked}
      disabled={loaded}
      aria-label={t('marketplace.installed.selectModel', { name: model.displayName })}
      onchange={(e) => oncheck(model, e.currentTarget.checked)}
    />
  {/if}
  <div class="min-w-48 flex-1">
    <p class="truncate text-sm font-semibold text-fg" title={model.repoId}>{model.displayName}</p>
    <p class="truncate text-xs text-fg-secondary">{model.repoId}</p>
  </div>
  <div class="flex items-center gap-1.5">
    <span title={quality ? t(`quant.quality.${quality}`) : undefined}>
      <Badge>{model.quant}</Badge>
    </span>
    {#if model.sizeLabel}<Badge>{model.sizeLabel}</Badge>{/if}
    {#if imported}
      <span title={t('marketplace.installed.importedFrom', { source: sourceName })}>
        <Badge tone="accent">{sourceName}</Badge>
      </span>
    {/if}
    {#if !model.available}
      <span title={t('marketplace.installed.missingHint')}>
        <Badge tone="poor">{t('marketplace.installed.missing')}</Badge>
      </span>
    {/if}
  </div>
  <span class="w-16 text-right text-sm text-fg tabular-nums">{formatBytes(model.totalBytes)}</span>
  <span class="w-28 text-sm text-fg-secondary">{lastUsed}</span>
  <span class="flex w-20 justify-start">
    {#if model.rating}<RatingBadge rating={model.rating} />{/if}
  </span>
  <div class="ml-auto flex items-center gap-1">
    <Button
      size="sm"
      disabled={!model.available}
      aria-label={t('marketplace.installed.chatWith', { name: model.displayName })}
      onclick={() => onchat(model)}
    >
      <MessageSquare class="size-3.5" aria-hidden="true" />
      {t('marketplace.installed.chat')}
    </Button>
    <IconButton
      label={platformText(
        'marketplace.installed.reveal',
        'marketplace.installed.revealMac',
        'marketplace.installed.revealWindows'
      )}
      size="sm"
      onclick={() => onreveal(model)}
    >
      <FolderOpen class="size-4" aria-hidden="true" />
    </IconButton>
    <IconButton
      label={loaded
        ? imported
          ? t('marketplace.installed.removeLoaded')
          : t('marketplace.installed.deleteLoaded')
        : imported
          ? t('marketplace.installed.remove')
          : t('marketplace.installed.delete')}
      size="sm"
      disabled={loaded}
      onclick={() => ondelete(model)}
    >
      <Trash2 class="size-4" aria-hidden="true" />
    </IconButton>
  </div>
</li>
