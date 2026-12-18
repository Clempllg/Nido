<script lang="ts">
  import { Compass } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { EmptyState } from '#lib/components/ui';
</script>

<EmptyState
  title={t('marketplace.empty.explore.title')}
  description={t('marketplace.empty.explore.description')}
>
  {#snippet icon()}<Compass class="size-6" aria-hidden="true" />{/snippet}
</EmptyState>
