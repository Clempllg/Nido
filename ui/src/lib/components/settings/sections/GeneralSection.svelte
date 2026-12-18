<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { models } from '#lib/stores/models.svelte';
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
  // "Default model" lists the installed models; "None" lets new chats follow the last used one.
  const modelOptions = $derived([
    { value: '', label: t('settings.general.defaultModelNone') },
    ...models.items
      .filter((m) => m.available)
      .map((m) => ({ value: m.id, label: `${m.displayName} · ${m.quant}` }))
  ]);
</script>

<SettingRow
  label={t('settings.general.defaultModel')}
  hint={t('settings.general.defaultModelHint')}
>
  <Select
    value={g.defaultModelId ?? ''}
    options={modelOptions}
    label={t('settings.general.defaultModel')}
    onValueChange={(v) => settings.update({ general: { defaultModelId: v || null } })}
  />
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

<SettingRow
  label={t('settings.general.continueGenerationInBackground')}
  hint={t('settings.general.continueGenerationInBackgroundHint')}
>
  <Switch
    checked={g.continueGenerationInBackground}
    label={t('settings.general.continueGenerationInBackground')}
    onCheckedChange={(v) => settings.update({ general: { continueGenerationInBackground: v } })}
  />
</SettingRow>
