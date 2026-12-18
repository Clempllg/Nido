<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { openExternal, openLogsFolder, type AppError } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { ui } from '#lib/stores/ui.svelte';
  import { APP_VERSION, LLAMA_CPP_VERSION, REPOSITORY_URL } from '#lib/version';
  import { Button } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  async function openLogs() {
    try {
      await openLogsFolder();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }
</script>

<SettingRow label={t('settings.about.version')}>
  <span class="text-sm text-fg-secondary">{APP_VERSION}</span>
</SettingRow>
<SettingRow label={t('settings.about.llama')}>
  <span class="text-sm text-fg-secondary">{LLAMA_CPP_VERSION}</span>
</SettingRow>
<SettingRow label={t('settings.about.license')}>
  <span class="text-sm text-fg-secondary">{t('settings.about.licenseValue')}</span>
</SettingRow>
<SettingRow label={t('settings.about.github')}>
  <Button size="sm" onclick={() => openExternal(REPOSITORY_URL)}>
    {t('settings.about.githubLink')}
  </Button>
</SettingRow>
<SettingRow label={t('settings.about.logs')}>
  <Button size="sm" onclick={openLogs}>{t('settings.about.openLogs')}</Button>
</SettingRow>
<SettingRow label={t('settings.about.notices')}>
  <Button size="sm" disabled>{t('settings.about.viewNotices')}</Button>
</SettingRow>
