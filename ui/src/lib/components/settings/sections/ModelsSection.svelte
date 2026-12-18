<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { settings } from '#lib/stores/settings.svelte';
  import { Button } from '../../ui';
  import SettingRow from '../SettingRow.svelte';
</script>

<p class="mb-2 text-xs text-fg-secondary">{t('settings.placeholder.models')}</p>
<SettingRow label={t('settings.models.folder')} hint={settings.value.models.directory}>
  <div class="flex gap-2">
    <Button size="sm" disabled>{t('settings.models.change')}</Button>
    <Button size="sm" disabled>{t('settings.models.reveal')}</Button>
  </div>
</SettingRow>
<SettingRow label={t('settings.models.disk')}>
  <span class="text-sm text-fg-secondary">{t('settings.models.diskValue')}</span>
</SettingRow>
<SettingRow label={t('settings.models.cleanup')}>
  <Button size="sm" disabled>{t('settings.models.cleanupAction')}</Button>
</SettingRow>
