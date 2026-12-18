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
    neutral: 'bg-surface text-fg-secondary ring-1 ring-border ring-inset',
    accent: 'bg-accent-subtle text-accent-text',
    good: 'bg-good-tint text-good-text ring-1 ring-good-edge ring-inset',
    fair: 'bg-fair-tint text-fair-text ring-1 ring-fair-edge ring-inset',
    poor: 'bg-poor-tint text-poor-text ring-1 ring-poor-edge ring-inset',
    wont: 'bg-surface text-wont-text ring-1 ring-wont-edge ring-inset'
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
