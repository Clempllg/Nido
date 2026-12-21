<script lang="ts">
  import { onMount, tick } from 'svelte';
  import {
    cleanupIncompleteDownloads,
    pickModelsDirectory,
    revealModelsDirectory,
    type AppError
  } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { platformText } from '#lib/i18n/platform';
  import { t } from '#lib/i18n/t';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { settings } from '#lib/stores/settings.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatBytes } from '#lib/utils/format';
  import { Button, ConfirmDialog, SegmentedControl } from '../../ui';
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

  let confirming = $state<'folder' | 'cleanup' | 'token' | null>(null);

  const change = () =>
    guarded(async () => {
      const picked = await pickModelsDirectory();
      if (!picked) return;
      await settings.update({ models: { directory: picked } });
      await models.refreshDisk();
    });

  const reveal = () => guarded(revealModelsDirectory);

  async function openExistingModels() {
    ui.setSettingsSection('providers');
    await tick();
    document.getElementById('import-title')?.focus();
  }

  async function cleanup() {
    confirming = null;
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

  const counts = ['1', '2', '3'].map((value) => ({ value, label: value }));

  let adding = $state(false);
  let token = $state('');
  let saving = $state(false);

  async function save() {
    saving = true;
    // The token goes straight to the Keychain through the backend and is dropped here.
    const ok = await downloads.saveToken(token);
    saving = false;
    token = '';
    if (ok) {
      adding = false;
      ui.toast(t('settings.downloads.tokenAdded'), 'success');
    }
  }

  async function remove() {
    confirming = null;
    if (await downloads.saveToken(null)) ui.toast(t('settings.downloads.tokenRemoved'), 'success');
  }
</script>

<SettingRow label={t('settings.models.folder')} hint={settings.value.models.directory}>
  <div class="flex gap-2">
    <Button size="sm" onclick={() => (confirming = 'folder')}>{t('settings.models.change')}</Button>
    <Button size="sm" onclick={reveal}>
      {platformText(
        'settings.models.reveal',
        'settings.models.revealMac',
        'settings.models.revealWindows'
      )}
    </Button>
  </div>
</SettingRow>
<p class="py-2 text-xs text-fg-secondary">
  {t('settings.models.folderHint')}
  <button type="button" class="underline hover:text-fg" onclick={openExistingModels}>
    {t('settings.models.existingModelsLink')}
  </button>
</p>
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
  <Button size="sm" disabled={cleaning} onclick={() => (confirming = 'cleanup')}>
    {t('settings.models.cleanupAction')}
  </Button>
</SettingRow>

<SettingRow
  label={t('settings.downloads.concurrent')}
  hint={t('settings.downloads.concurrentHint')}
>
  <SegmentedControl
    value={String(settings.value.downloads.concurrent)}
    options={counts}
    label={t('settings.downloads.concurrent')}
    onValueChange={(v) => settings.update({ downloads: { concurrent: Number(v) } })}
  />
</SettingRow>
<SettingRow
  label={t('settings.downloads.token')}
  hint={downloads.hasToken
    ? t('settings.downloads.tokenSaved')
    : platformText(
        'settings.downloads.tokenHint',
        'settings.downloads.tokenHintMac',
        'settings.downloads.tokenHintWindows'
      )}
>
  {#if downloads.hasToken}
    <Button size="sm" variant="danger" onclick={() => (confirming = 'token')}>
      {t('settings.downloads.removeToken')}
    </Button>
  {:else if adding}
    <form
      class="flex items-center gap-2"
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <input
        type="password"
        bind:value={token}
        aria-label={t('settings.downloads.tokenInputLabel')}
        placeholder={t('settings.downloads.tokenPlaceholder')}
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        class="h-(--control-h-sm) w-44 rounded-md border border-border bg-surface px-2 text-xs text-fg placeholder:text-fg-secondary"
      />
      <Button size="sm" variant="primary" type="submit" disabled={saving || token.trim() === ''}>
        {t('settings.downloads.tokenSave')}
      </Button>
    </form>
  {:else}
    <Button size="sm" onclick={() => (adding = true)}>{t('settings.downloads.addToken')}</Button>
  {/if}
</SettingRow>

<ConfirmDialog
  open={confirming === 'folder'}
  title={t('settings.models.changeConfirm.title')}
  description={t('settings.models.changeConfirm.description')}
  confirmLabel={t('settings.models.changeConfirm.confirm')}
  onconfirm={() => {
    confirming = null;
    void change();
  }}
  oncancel={() => (confirming = null)}
/>
<ConfirmDialog
  open={confirming === 'cleanup'}
  title={t('settings.models.cleanupConfirm.title')}
  description={t('settings.models.cleanupConfirm.description', {
    size: formatBytes(disk?.incompleteBytes ?? 0)
  })}
  confirmLabel={t('settings.models.cleanupConfirm.confirm')}
  destructive
  onconfirm={cleanup}
  oncancel={() => (confirming = null)}
/>
<ConfirmDialog
  open={confirming === 'token'}
  title={t('settings.downloads.removeTokenConfirm.title')}
  description={t('settings.downloads.removeTokenConfirm.description')}
  confirmLabel={t('settings.downloads.removeTokenConfirm.confirm')}
  destructive
  onconfirm={remove}
  oncancel={() => (confirming = null)}
/>
