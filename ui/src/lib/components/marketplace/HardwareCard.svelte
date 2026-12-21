<script lang="ts">
  import { onMount } from 'svelte';
  import { Cpu } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { hardware } from '#lib/stores/hardware.svelte';
  import { formatBytes, formatMemory } from '#lib/utils/format';
  import { hardwareGpuName, memoryAmounts } from '#lib/utils/hardware';
  import { Card, Skeleton } from '../ui';

  onMount(() => {
    void hardware.load();
  });

  const summary = $derived.by(() => {
    const p = hardware.profile;
    if (!p) return '';
    const topology = p.memoryTopology;
    if (topology.kind !== 'unified') {
      const gpu = hardwareGpuName(p);
      const params = {
        machine: p.machineName,
        chip: p.chipName,
        ram: formatMemory(topology.ramBytes),
        gpu: gpu ?? t('common.unknown'),
        vram: topology.kind === 'discrete' ? formatMemory(topology.vramBytes) : ''
      };
      const base = t(
        topology.kind === 'discrete'
          ? 'marketplace.hardware.discreteSummary'
          : gpu
            ? 'marketplace.hardware.sharedGpuSummary'
            : 'marketplace.hardware.cpuSummary',
        params
      );
      return p.memoryBandwidthGbps === null
        ? base
        : base +
            t('marketplace.hardware.bandwidthSuffix', {
              bandwidth: Math.round(p.memoryBandwidthGbps)
            });
    }
    const memory = memoryAmounts(topology);
    const params = {
      machine: p.machineName,
      chip: p.chipName,
      memory: formatMemory(memory.total),
      usable: formatBytes(memory.usable)
    };
    return p.memoryBandwidthGbps === null
      ? t('marketplace.hardware.summaryNoBandwidth', params)
      : t('marketplace.hardware.summary', {
          ...params,
          bandwidth: Math.round(p.memoryBandwidthGbps)
        });
  });
</script>

<Card class="flex items-center gap-3" aria-label={t('marketplace.hardware.title')}>
  <div
    class="flex size-10 shrink-0 items-center justify-center rounded-md bg-accent-subtle text-accent-text"
  >
    <Cpu class="size-5" aria-hidden="true" />
  </div>
  <div class="min-w-0 flex-1">
    <h2 class="text-sm font-semibold text-fg">{t('marketplace.hardware.title')}</h2>
    {#if hardware.profile}
      <p class="text-sm text-fg-secondary" data-selectable>{summary}</p>
      <p class="mt-1 text-xs text-fg-secondary">{t('rating.legend')}</p>
    {:else}
      <Skeleton class="mt-1 h-4 w-3/4" />
      <span class="sr-only">{t('marketplace.hardware.loading')}</span>
    {/if}
  </div>
</Card>
