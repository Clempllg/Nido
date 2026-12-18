<script lang="ts">
  import { HardDrive } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { EmptyState } from '#lib/components/ui';
</script>

<EmptyState
  title={t('marketplace.empty.installed.title')}
  description={t('marketplace.empty.installed.description')}
>
  {#snippet icon()}<HardDrive class="size-6" aria-hidden="true" />{/snippet}
</EmptyState>
