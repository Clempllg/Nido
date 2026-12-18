<script lang="ts">
  import { ArrowLeftRight } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { appear } from '#lib/motion';

  let { model }: { model: string } = $props();
</script>

<div use:appear role="separator" class="my-4 flex items-center gap-3 text-xs text-fg-secondary">
  <span class="h-px flex-1 bg-border"></span>
  <span class="inline-flex items-center gap-1.5">
    <ArrowLeftRight class="size-3.5" aria-hidden="true" />
    {t('chat.switched', { model })}
  </span>
  <span class="h-px flex-1 bg-border"></span>
</div>
