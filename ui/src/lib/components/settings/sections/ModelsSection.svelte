<script lang="ts">
  import { onMount } from 'svelte';
  import {
    cleanupIncompleteDownloads,
    pickModelsDirectory,
    revealModelsDirectory,
    type AppError
  } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { t } from '#lib/i18n/t';
  import { models } from '#lib/stores/models.svelte';
  import { settings } from '#lib/stores/settings.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatBytes } from '#lib/utils/format';
  import { Button } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  let cleaning = $state(false);

  onMount(() => {
    void models.refreshDisk();
  });

  const disk = $derived(models.disk);

  async function guarded(action: () => Promise<void>) {
    try {
      await action();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  const change = () =>
    guarded(async () => {
      const picked = await pickModelsDirectory();
      if (!picked) return;
      await settings.update({ models: { directory: picked } });
      await models.refreshDisk();
    });

  const reveal = () => guarded(revealModelsDirectory);

  async function cleanup() {
    cleaning = true;
    await guarded(async () => {
      const freed = await cleanupIncompleteDownloads();
      ui.toast(
        freed > 0
          ? t('settings.models.cleanupDone', { size: formatBytes(freed) })
          : t('settings.models.cleanupNothing'),
        'success'
      );
      await models.refreshDisk();
    });
    cleaning = false;
  }
</script>

<SettingRow label={t('settings.models.folder')} hint={settings.value.models.directory}>
  <div class="flex gap-2">
    <Button size="sm" onclick={change}>{t('settings.models.change')}</Button>
    <Button size="sm" onclick={reveal}>{t('settings.models.reveal')}</Button>
  </div>
</SettingRow>
<SettingRow label={t('settings.models.disk')}>
  <div class="flex flex-col items-end gap-0.5 text-sm text-fg-secondary" data-testid="models-disk">
    {#if disk}
      <span>
        {t('settings.models.diskValue', {
          used: formatBytes(disk.modelsBytes),
          free: formatBytes(disk.freeBytes)
        })}
      </span>
      {#if disk.incompleteBytes > 0}
        <span class="text-xs">
          {t('settings.models.diskIncomplete', { size: formatBytes(disk.incompleteBytes) })}
        </span>
      {/if}
    {:else}
      <span>{t('settings.models.diskUnknown')}</span>
    {/if}
  </div>
</SettingRow>
<SettingRow label={t('settings.models.cleanup')}>
  <Button size="sm" disabled={cleaning} onclick={cleanup}>
    {t('settings.models.cleanupAction')}
  </Button>
</SettingRow>
