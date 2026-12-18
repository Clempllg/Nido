<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { settings } from '#lib/stores/settings.svelte';
  import { Button, SegmentedControl } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  const counts = ['1', '2', '3'].map((value) => ({ value, label: value }));
</script>

<p class="mb-2 text-xs text-fg-secondary">{t('settings.placeholder.downloads')}</p>
<SettingRow label={t('settings.downloads.concurrent')}>
  <SegmentedControl
    value={String(settings.value.downloads.concurrent)}
    options={counts}
    label={t('settings.downloads.concurrent')}
    onValueChange={(v) => settings.update({ downloads: { concurrent: Number(v) } })}
  />
</SettingRow>
<SettingRow label={t('settings.downloads.token')} hint={t('settings.downloads.tokenHint')}>
  <Button size="sm" disabled>{t('settings.downloads.addToken')}</Button>
</SettingRow>
