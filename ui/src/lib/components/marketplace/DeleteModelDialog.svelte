<script lang="ts">
  import type { InstalledModel } from '#lib/api';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { formatBytes } from '#lib/utils/format';
  import { Button, Dialog } from '../ui';

  interface Props {
    /** The model awaiting confirmation; the dialog is open while it is set. */
    model: InstalledModel | null;
    busy?: boolean;
    onconfirm: (model: InstalledModel) => void;
    oncancel: () => void;
  }

  let { model, busy = false, onconfirm, oncancel }: Props = $props();

  // Keep the last model while the dialog animates out.
  let shown = $state<InstalledModel | null>(null);
  $effect(() => {
    if (model) shown = model;
  });
  // Imported models are only unregistered: their files are never deleted.
  const imported = $derived(!!shown && shown.source !== 'nido');
</script>

<Dialog
  open={model !== null}
  onOpenChange={(open) => !open && oncancel()}
  title={imported
    ? t('marketplace.installed.removeConfirm.title', { name: shown?.displayName ?? '' })
    : t('marketplace.installed.confirm.title', { name: shown?.displayName ?? '' })}
  class="w-[26rem]"
>
  <div class="flex flex-col gap-5 px-6 pt-2 pb-5">
    <p class="text-sm text-fg-secondary">
      {#if imported && shown}
        {t('marketplace.installed.removeConfirm.description', {
          source: t(`settings.providers.sources.${shown.source}` as MessageKey)
        })}
      {:else}
        {t('marketplace.installed.confirm.description', {
          quant: shown?.quant ?? '',
          size: formatBytes(shown?.totalBytes ?? 0)
        })}
      {/if}
    </p>
    <div class="flex justify-end gap-2">
      <Button onclick={oncancel}>{t('common.cancel')}</Button>
      <Button variant="primary" disabled={busy || !shown} onclick={() => shown && onconfirm(shown)}>
        {imported
          ? t('marketplace.installed.removeConfirm.confirm')
          : t('marketplace.installed.confirm.confirm')}
      </Button>
    </div>
  </div>
</Dialog>
