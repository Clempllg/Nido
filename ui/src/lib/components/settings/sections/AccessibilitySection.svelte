<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { settings } from '#lib/stores/settings.svelte';
  import type { ReduceMotion, TextSize } from '#lib/api';
  import { SegmentedControl, Switch } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  const a = $derived(settings.value.accessibility);

  const motion = (['system', 'on', 'off'] as const).map((value) => ({
    value,
    label: t(`settings.accessibility.reduceMotionOptions.${value}`)
  }));
  const sizes = (['s', 'm', 'l', 'xl'] as const).map((value) => ({
    value,
    label: t(`settings.accessibility.textSizeOptions.${value}`)
  }));
</script>

<SettingRow
  label={t('settings.accessibility.reduceMotion')}
  hint={t('settings.accessibility.reduceMotionHint')}
>
  <SegmentedControl
    value={a.reduceMotion}
    options={motion}
    label={t('settings.accessibility.reduceMotion')}
    onValueChange={(v) => settings.update({ accessibility: { reduceMotion: v as ReduceMotion } })}
  />
</SettingRow>
<SettingRow
  label={t('settings.accessibility.increaseContrast')}
  hint={t('settings.accessibility.increaseContrastHint')}
>
  <Switch
    checked={a.increaseContrast}
    label={t('settings.accessibility.increaseContrast')}
    onCheckedChange={(v) => settings.update({ accessibility: { increaseContrast: v } })}
  />
</SettingRow>
<SettingRow label={t('settings.accessibility.textSize')}>
  <SegmentedControl
    value={a.textSize}
    options={sizes}
    label={t('settings.accessibility.textSize')}
    onValueChange={(v) => settings.update({ accessibility: { textSize: v as TextSize } })}
  />
</SettingRow>
<SettingRow
  label={t('settings.accessibility.focusRing')}
  hint={t('settings.accessibility.focusRingHint')}
>
  <Switch
    checked={a.alwaysShowFocusRing}
    label={t('settings.accessibility.focusRing')}
    onCheckedChange={(v) => settings.update({ accessibility: { alwaysShowFocusRing: v } })}
  />
</SettingRow>
