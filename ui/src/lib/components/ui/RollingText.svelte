<script lang="ts">
  import { rollSwap } from '#lib/motion';
  import { cn } from '#lib/utils/cn';

  interface Props {
    text: string;
    class?: string;
  }

  let { text, class: className }: Props = $props();
</script>

<!-- When `text` changes the old label rolls up and out while the new one rolls in from below. -->
<span class={cn('inline-grid min-w-0 overflow-hidden', className)}>
  {#key text}
    <span class="col-start-1 row-start-1 truncate" in:rollSwap out:rollSwap>{text}</span>
  {/key}
</span>
