<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { settings } from '#lib/stores/settings.svelte';
  import type { DefaultPreset, NewChatModel } from '#lib/api';
  import { SegmentedControl, Select, Switch } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  const g = $derived(settings.value.general);

  const presets = (['precise', 'balanced', 'creative'] as const).map((value) => ({
    value,
    label: t(`settings.general.presets.${value}`)
  }));
  const newChatOptions = (['lastUsed', 'default'] as const).map((value) => ({
    value,
    label: t(`settings.general.newChatModelOptions.${value}`)
  }));
  const noModels = [{ value: '', label: t('settings.general.defaultModelNone') }];
</script>

<SettingRow
  label={t('settings.general.defaultModel')}
  hint={t('settings.general.defaultModelHint')}
>
  <Select value="" options={noModels} label={t('settings.general.defaultModel')} disabled />
</SettingRow>
<SettingRow label={t('settings.general.defaultPreset')}>
  <SegmentedControl
    value={g.defaultPreset}
    options={presets}
    label={t('settings.general.defaultPreset')}
    onValueChange={(v) => settings.update({ general: { defaultPreset: v as DefaultPreset } })}
  />
</SettingRow>
<SettingRow label={t('settings.general.newChatModel')}>
  <Select
    value={g.newChatModel}
    options={newChatOptions}
    label={t('settings.general.newChatModel')}
    onValueChange={(v) => settings.update({ general: { newChatModel: v as NewChatModel } })}
  />
</SettingRow>
<SettingRow
  label={t('settings.general.launchAtLogin')}
  hint={t('settings.general.launchAtLoginHint')}
>
  <Switch
    checked={g.launchAtLogin}
    label={t('settings.general.launchAtLogin')}
    onCheckedChange={(v) => settings.update({ general: { launchAtLogin: v } })}
  />
</SettingRow>
