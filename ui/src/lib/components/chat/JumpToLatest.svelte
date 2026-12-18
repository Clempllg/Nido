<script lang="ts">
  import { ArrowDown } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { fadeSlide } from '#lib/motion';

  let { onclick }: { onclick: () => void } = $props();
</script>

<button
  type="button"
  transition:fadeSlide|global={{ y: 8 }}
  {onclick}
  class="inline-flex items-center gap-1.5 rounded-full border border-border bg-elevated px-3 py-1.5 text-xs text-fg shadow-md transition-colors duration-(--dur-fast) ease-standard hover:bg-surface"
>
  <ArrowDown class="size-3.5" aria-hidden="true" />
  {t('chat.jump')}
</button>
