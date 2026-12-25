<script lang="ts">
  import { onMount } from 'svelte';
  import { RefreshCw } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { errorMessage } from '#lib/i18n/errors';
  import { hardware } from '#lib/stores/hardware.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatBytes, formatMemory } from '#lib/utils/format';
  import { hardwareGpuName, memoryAmounts } from '#lib/utils/hardware';
  import { Button, ProgressRing, Skeleton } from '../../ui';
  import SettingRow from '../SettingRow.svelte';

  onMount(() => {
    void hardware.load();
  });

  const rows = $derived.by(() => {
    const p = hardware.profile;
    if (!p) return [];
    const memory = memoryAmounts(p.memoryTopology);
    const gpu = hardwareGpuName(p);
    return [
      [t('settings.hardware.machine'), p.machineName],
      [t('settings.hardware.model'), p.modelIdentifier],
      [t('settings.hardware.chip'), p.chipName],
      [
        t('settings.hardware.cpu'),
        // Windows counts every physical core together and reports no efficiency cores.
        p.cpuPerformanceCores === 0
          ? t('common.unknown')
          : p.cpuEfficiencyCores === 0
            ? String(p.cpuPerformanceCores)
            : t('settings.hardware.cpuValue', {
                performance: p.cpuPerformanceCores,
                efficiency: p.cpuEfficiencyCores
              })
      ],
      ...(p.memoryTopology.kind === 'unified'
        ? [
            [
              t('settings.hardware.gpu'),
              p.gpuCores === null ? t('common.unknown') : String(p.gpuCores)
            ],
            [t('settings.hardware.memory'), formatMemory(memory.total)],
            [t('settings.hardware.usable'), formatBytes(memory.usable)]
          ]
        : [
            ...(p.memoryTopology.kind === 'discrete' || gpu
              ? [[t('settings.hardware.gpuName'), gpu ?? t('common.unknown')]]
              : []),
            [t('settings.hardware.ram'), formatMemory(p.memoryTopology.ramBytes)],
            ...(p.memoryTopology.kind === 'discrete'
              ? [[t('settings.hardware.vram'), formatMemory(p.memoryTopology.vramBytes)]]
              : [])
          ]),
      [
        t('settings.hardware.bandwidth'),
        p.memoryBandwidthGbps === null
          ? t('common.unknown')
          : t('settings.hardware.bandwidthValue', { value: p.memoryBandwidthGbps })
      ],
      [t('settings.hardware.os'), `${p.osName} ${p.osVersion}`.trim()]
    ] as [string, string][];
  });

  async function rescan() {
    if (await hardware.rescan()) ui.toast(t('settings.hardware.rescanned'), 'success');
  }
</script>

<h3 class="mb-1 text-sm font-semibold text-fg">{t('settings.hardware.profile')}</h3>

{#if hardware.profile}
  <div data-selectable>
    {#each rows as [label, value] (label)}
      <SettingRow {label}>
        <span class="text-sm text-fg-secondary">{value}</span>
      </SettingRow>
    {/each}
  </div>
{:else if hardware.error}
  <div
    role="alert"
    class="flex items-center justify-between gap-4 rounded-md bg-surface p-3 text-sm"
  >
    <span>{errorMessage(hardware.error)}</span>
    <Button size="sm" onclick={() => hardware.load()}>{t('common.retry')}</Button>
  </div>
{:else}
  <div class="flex flex-col gap-3 py-2" aria-busy="true">
    {#each [0, 1, 2, 3, 4, 5] as i (i)}
      <Skeleton class="h-5 w-full" />
    {/each}
  </div>
{/if}

<p class="mt-4 text-xs text-fg-secondary">
  {t(
    hardware.profile?.memoryTopology.kind === 'discrete'
      ? 'settings.hardware.discreteExplanation'
      : hardware.profile?.memoryTopology.kind === 'cpuOnly'
        ? 'settings.hardware.cpuExplanation'
        : 'settings.hardware.explanation'
  )}
</p>
<div class="mt-3">
  <Button onclick={rescan} disabled={hardware.loading}>
    {#if hardware.loading}
      <ProgressRing value={null} size={14} />
      {t('settings.hardware.rescanning')}
    {:else}
      <RefreshCw class="size-3.5" aria-hidden="true" />
      {t('settings.hardware.rescan')}
    {/if}
  </Button>
</div>
