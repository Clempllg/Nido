<script lang="ts">
  import type { FlashAttention } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { settings } from '#lib/stores/settings.svelte';
  import { formatContext } from '#lib/utils/format';
  import { SegmentedControl, Select } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  const e = $derived(settings.value.engine);

  const CONTEXT_STEPS = [2048, 4096, 8192, 16384, 32768, 65536, 131072];
  /** The steps plus the current value, so a stored custom value stays selectable. */
  const contextOptions = (current: number) =>
    [...new Set([...CONTEXT_STEPS, current])]
      .sort((a, b) => a - b)
      .map((value) => ({ value: String(value), label: formatContext(value) }));
  const flashOptions = (['auto', 'on', 'off'] as const).map((value) => ({
    value,
    label: t(`settings.engine.flashOptions.${value}`)
  }));

  /** Parses a count field; empty or invalid means "automatic". */
  function count(raw: string): number | null {
    const n = Math.round(Number(raw));
    return raw.trim() === '' || !Number.isFinite(n) || n <= 0 ? null : n;
  }
</script>

<p class="mb-2 text-xs text-fg-secondary">{t('settings.engine.note')}</p>
<SettingRow
  label={t('settings.engine.contextLength')}
  hint={t('settings.engine.contextLengthHint')}
>
  <Select
    label={t('settings.engine.contextLength')}
    value={String(e.contextLength)}
    options={contextOptions(e.contextLength)}
    onValueChange={(v) =>
      // One setting: Marketplace ratings and estimates use the context models load with.
      settings.update({ engine: { contextLength: Number(v), estimateContextLength: Number(v) } })}
  />
</SettingRow>
<SettingRow label={t('settings.engine.gpuLayers')}>
  <div class="flex items-center gap-3">
    <SegmentedControl
      label={t('settings.engine.gpuLayers')}
      value={typeof e.gpuLayers === 'number' ? 'custom' : e.gpuLayers}
      options={[
        { value: 'auto', label: t('settings.engine.gpuLayersAuto') },
        { value: 'all', label: t('settings.engine.gpuLayersAll') },
        { value: 'custom', label: t('settings.engine.gpuLayersCustom') }
      ]}
      onValueChange={(v) =>
        settings.update({
          engine: { gpuLayers: v === 'custom' ? 99 : v === 'all' ? 'all' : 'auto' }
        })}
    />
    {#if typeof e.gpuLayers === 'number'}
      <input
        type="number"
        min="0"
        step="1"
        aria-label={t('settings.engine.gpuCount')}
        value={e.gpuLayers}
        onchange={(ev) => {
          const typed = ev.currentTarget.valueAsNumber;
          // An empty field is not "0 layers" (CPU only): keep the previous value.
          if (!Number.isFinite(typed)) {
            ev.currentTarget.value = String(e.gpuLayers);
            return;
          }
          void settings.update({ engine: { gpuLayers: Math.max(0, Math.round(typed)) } });
        }}
        class="h-(--control-h-sm) w-20 rounded-md border border-border bg-bg px-2 text-sm text-fg tabular-nums"
      />
    {/if}
  </div>
</SettingRow>
<SettingRow label={t('settings.engine.flashAttention')}>
  <SegmentedControl
    label={t('settings.engine.flashAttention')}
    value={e.flashAttention}
    options={flashOptions}
    onValueChange={(v) => settings.update({ engine: { flashAttention: v as FlashAttention } })}
  />
</SettingRow>
<SettingRow label={t('settings.engine.threads')}>
  <input
    type="number"
    min="0"
    step="1"
    aria-label={t('settings.engine.threads')}
    placeholder={t('settings.engine.threadsAuto')}
    value={e.threads === 'auto' ? '' : e.threads}
    onchange={(ev) =>
      settings.update({ engine: { threads: count(ev.currentTarget.value) ?? 'auto' } })}
    class="h-(--control-h-sm) w-28 rounded-md border border-border bg-bg px-2 text-sm text-fg tabular-nums placeholder:text-fg-secondary"
  />
</SettingRow>
<SettingRow label={t('settings.engine.batchSize')}>
  <input
    type="number"
    min="0"
    step="1"
    aria-label={t('settings.engine.batchSize')}
    placeholder={t('settings.engine.batchSizeDefault')}
    value={e.batchSize ?? ''}
    onchange={(ev) => settings.update({ engine: { batchSize: count(ev.currentTarget.value) } })}
    class="h-(--control-h-sm) w-28 rounded-md border border-border bg-bg px-2 text-sm text-fg tabular-nums placeholder:text-fg-secondary"
  />
</SettingRow>
