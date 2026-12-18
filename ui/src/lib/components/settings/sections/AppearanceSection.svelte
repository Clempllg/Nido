<script lang="ts">
  import { RadioGroup } from 'bits-ui';
  import { Check } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { settings } from '#lib/stores/settings.svelte';
  import type { AccentColor, Density, Theme } from '#lib/api';
  import { SegmentedControl } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  const a = $derived(settings.value.appearance);

  const themes = (['system', 'light', 'dark'] as const).map((value) => ({
    value,
    label: t(`settings.appearance.themeOptions.${value}`)
  }));
  const densities = (['comfortable', 'compact'] as const).map((value) => ({
    value,
    label: t(`settings.appearance.densityOptions.${value}`)
  }));
  const accents = ['blue', 'purple', 'pink', 'orange', 'green', 'graphite'] as const;
</script>

<SettingRow label={t('settings.appearance.theme')}>
  <SegmentedControl
    value={a.theme}
    options={themes}
    label={t('settings.appearance.theme')}
    onValueChange={(v) => settings.update({ appearance: { theme: v as Theme } })}
  />
</SettingRow>
<SettingRow label={t('settings.appearance.accent')}>
  <RadioGroup.Root
    value={a.accentColor}
    onValueChange={(v) => settings.update({ appearance: { accentColor: v as AccentColor } })}
    aria-label={t('settings.appearance.accent')}
    orientation="horizontal"
    class="flex gap-2"
  >
    {#each accents as accent (accent)}
      <RadioGroup.Item
        value={accent}
        aria-label={t(`settings.appearance.accentOptions.${accent}`)}
        class="flex size-6 items-center justify-center rounded-full border border-border-strong text-accent-fg transition-transform duration-(--dur-fast) ease-standard hover:scale-110"
        style="background: var(--swatch-{accent})"
      >
        {#snippet children({ checked })}
          {#if checked}<Check class="size-3.5" aria-hidden="true" />{/if}
        {/snippet}
      </RadioGroup.Item>
    {/each}
  </RadioGroup.Root>
</SettingRow>
<SettingRow label={t('settings.appearance.density')}>
  <SegmentedControl
    value={a.density}
    options={densities}
    label={t('settings.appearance.density')}
    onValueChange={(v) => settings.update({ appearance: { density: v as Density } })}
  />
</SettingRow>
