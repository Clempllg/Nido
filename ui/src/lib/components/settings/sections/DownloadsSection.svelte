<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { settings } from '#lib/stores/settings.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { Button, SegmentedControl } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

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
    if (await downloads.saveToken(null)) ui.toast(t('settings.downloads.tokenRemoved'), 'success');
  }
</script>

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
  hint={downloads.hasToken ? t('settings.downloads.tokenSaved') : t('settings.downloads.tokenHint')}
>
  {#if downloads.hasToken}
    <Button size="sm" variant="danger" onclick={remove}>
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
