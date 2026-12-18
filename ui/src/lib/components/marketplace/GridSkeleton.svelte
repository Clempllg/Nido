<script lang="ts">
  import { t } from '#lib/i18n/t';
  import { Skeleton } from '../ui';

  let { count = 6 }: { count?: number } = $props();
</script>

<div aria-busy="true" class="grid grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-4">
  {#each Array.from({ length: count }, (_, i) => i) as i (i)}
    <Skeleton class="h-32 rounded-lg" />
  {/each}
  <span class="sr-only">{t('common.loading')}</span>
</div>
