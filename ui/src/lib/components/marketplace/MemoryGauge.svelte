<script lang="ts">
  import type { Estimate } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { formatApprox, formatBytes } from '#lib/utils/format';
  import { Gauge } from '../ui';

  let { estimate }: { estimate: Estimate } = $props();

  const caption = $derived(
    t('marketplace.detail.gaugeCaption', {
      used: formatApprox(formatBytes(estimate.totalBytes), estimate.isApproximate),
      total: formatBytes(estimate.budgetBytes)
    })
  );
</script>

<div class="flex flex-col gap-1">
  <Gauge used={estimate.totalBytes} total={estimate.budgetBytes} {caption} />
  <p class="text-xs text-fg-secondary">
    {t('marketplace.detail.breakdown', {
      weights: formatBytes(estimate.weightsBytes),
      kv: formatBytes(estimate.kvCacheBytes),
      overhead: formatBytes(estimate.overheadBytes)
    })}
  </p>
</div>
