<script lang="ts">
  import { WifiOff } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { Badge } from '../ui';
</script>

<span role="status" title={t('marketplace.offlineHint')} class="inline-flex">
  <Badge tone="fair">
    <WifiOff class="size-3" aria-hidden="true" />
    {t('marketplace.offline')}
  </Badge>
</span>
