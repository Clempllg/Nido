<script lang="ts">
  import type { Snippet } from 'svelte';
  import { cn } from '#lib/utils/cn';

  interface Props {
    tone?: 'neutral' | 'accent' | 'good' | 'fair' | 'poor' | 'wont';
    class?: string;
    children?: Snippet;
  }

  let { tone = 'neutral', class: className, children }: Props = $props();

  const tones = {
    neutral: 'bg-surface text-fg-secondary',
    accent: 'bg-accent-subtle text-accent-text',
    good: 'bg-surface text-good-text',
    fair: 'bg-surface text-fair-text',
    poor: 'bg-surface text-poor-text',
    wont: 'bg-surface text-wont-text'
  } as const;
</script>

<span
  class={cn(
    'inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium whitespace-nowrap',
    'transition-colors duration-(--dur-base) ease-standard',
    tones[tone],
    className
  )}
>
  {@render children?.()}
</span>
