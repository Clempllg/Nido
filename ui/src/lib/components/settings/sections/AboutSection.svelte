<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { openExternal, openLogsFolder, readThirdPartyNotices, type AppError } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { ui } from '#lib/stores/ui.svelte';
  import { APP_VERSION, LLAMA_CPP_VERSION, REPOSITORY_URL } from '#lib/version';
  import { Button, Dialog } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  async function openLogs() {
    try {
      await openLogsFolder();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  let noticesOpen = $state(false);
  let notices = $state<string | null>(null);
  let noticesFailed = $state(false);

  async function openNotices() {
    noticesOpen = true;
    if (notices !== null) return;
    noticesFailed = false;
    try {
      notices = await readThirdPartyNotices();
    } catch {
      noticesFailed = true;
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
  <Button size="sm" onclick={openNotices}>{t('settings.about.viewNotices')}</Button>
</SettingRow>

<Dialog
  bind:open={noticesOpen}
  title={t('settings.about.notices')}
  description={t('settings.about.noticesDescription')}
  class="h-[34rem] w-[44rem]"
>
  <div class="min-h-0 flex-1 overflow-auto px-6 pt-3 pb-5">
    {#if noticesFailed}
      <p class="text-sm text-fg-secondary">{t('settings.about.noticesError')}</p>
    {:else if notices === null}
      <p class="text-sm text-fg-secondary">{t('settings.about.noticesLoading')}</p>
    {:else}
      <pre
        class="font-mono text-xs break-words whitespace-pre-wrap text-fg-secondary"
        data-testid="notices-text">{notices}</pre>
    {/if}
  </div>
</Dialog>
