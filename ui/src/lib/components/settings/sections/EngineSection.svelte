<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { settings } from '#lib/stores/settings.svelte';
  import SettingRow from '../SettingRow.svelte';

  const e = $derived(settings.value.engine);
</script>

<p class="mb-2 text-xs text-fg-secondary">{t('settings.placeholder.engine')}</p>
<SettingRow label={t('settings.engine.contextLength')}>
  <span class="text-sm text-fg-secondary">{e.contextLength.toLocaleString('en-US')}</span>
</SettingRow>
<SettingRow label={t('settings.engine.gpuLayers')}>
  <span class="text-sm text-fg-secondary">
    {e.gpuLayers === 'all' ? t('settings.engine.gpuLayersAll') : e.gpuLayers}
  </span>
</SettingRow>
<SettingRow label={t('settings.engine.flashAttention')}>
  <span class="text-sm text-fg-secondary">
    {t(`settings.engine.flashOptions.${e.flashAttention}`)}
  </span>
</SettingRow>
<SettingRow label={t('settings.engine.threads')}>
  <span class="text-sm text-fg-secondary">
    {e.threads === 'auto' ? t('settings.engine.threadsAuto') : e.threads}
  </span>
</SettingRow>
<SettingRow label={t('settings.engine.batchSize')}>
  <span class="text-sm text-fg-secondary">
    {e.batchSize ?? t('settings.engine.batchSizeDefault')}
  </span>
</SettingRow>
<SettingRow label={t('settings.engine.estimateContext')}>
  <span class="text-sm text-fg-secondary">{e.estimateContextLength.toLocaleString('en-US')}</span>
</SettingRow>
