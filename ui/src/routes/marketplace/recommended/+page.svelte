<script lang="ts">
  import { Sparkles } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { EmptyState } from '#lib/components/ui';
</script>

<EmptyState
  title={t('marketplace.empty.recommended.title')}
  description={t('marketplace.empty.recommended.description')}
>
  {#snippet icon()}<Sparkles class="size-6" aria-hidden="true" />{/snippet}
</EmptyState>
