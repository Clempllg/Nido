<script lang="ts">
  import { onMount } from 'svelte';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { thinkingStates, thinkSwap } from '#lib/motion';
  import { cn } from '#lib/utils/cn';

  interface Props {
    class?: string;
  }

  let { class: className }: Props = $props();

  const keys = Array.from({ length: 20 }, (_, i) => `s${i}`);
  const states = keys.map((k) => t(`chat.thinkingStates.${k}` as MessageKey));
  // The longest state sets the box width, so the line never resizes mid-swap.
  const longest = states.reduce((a, b) => (b.length > a.length ? b : a), '');

  // Phrases come in a random order, none twice until every one has been shown, and never the same
  // one back to back.
  let bag: number[] = [];
  function nextIndex(previous: number): number {
    if (bag.length === 0) {
      bag = states.map((_, i) => i).filter((i) => i !== previous);
      for (let i = bag.length - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        [bag[i], bag[j]] = [bag[j]!, bag[i]!];
      }
    }
    return bag.pop() ?? 0;
  }

  let index = $state(nextIndex(-1));

  onMount(() => {
    const timer = setInterval(() => (index = nextIndex(index)), thinkingStates.hold);
    return () => clearInterval(timer);
  });
</script>

<!-- The animated line is decorative: assistive technology gets one static label, not a rolling one. -->
<span class={cn('nido-think', className)}>
  <span class="sr-only">{t('chat.reasoning.live')}</span>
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
