<script lang="ts">
  import { onMount } from 'svelte';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { thinkingStates, thinkSwap } from '#lib/motion';
  import { cn } from '#lib/utils/cn';

  interface Props {
    class?: string;
  }

  let { class: className }: Props = $props();

  const keys = ['s0', 's1', 's2', 's3', 's4'] as const;
  const states = keys.map((k) => t(`chat.thinkingStates.${k}` as MessageKey));
  // The longest state sets the box width, so the line never resizes mid-swap.
  const longest = states.reduce((a, b) => (b.length > a.length ? b : a), '');

  let index = $state(0);

  onMount(() => {
    const timer = setInterval(() => (index = (index + 1) % states.length), thinkingStates.hold);
    return () => clearInterval(timer);
  });
</script>

<!-- The animated line is decorative: assistive technology gets one static label, not a rolling one. -->
<span class={cn('nido-think', className)}>
  <span class="sr-only">{states[0]}</span>
  <span class="nido-think-sizer" aria-hidden="true">{longest}</span>
  {#each [index] as current (current)}
    <span
      class="nido-think-text"
      data-text={states[current]}
      aria-hidden="true"
      in:thinkSwap
      out:thinkSwap
    >
      {states[current]}
    </span>
  {/each}
</span>
