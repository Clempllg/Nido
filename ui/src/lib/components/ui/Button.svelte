<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import { cn } from '#lib/utils/cn';

  interface Props extends HTMLButtonAttributes {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    size?: 'sm' | 'md';
    children?: Snippet;
  }

  let { variant = 'secondary', size = 'md', class: className, children, ...rest }: Props = $props();

  const variants = {
    primary: 'bg-accent text-accent-fg hover:bg-accent-hover border-transparent',
    secondary: 'bg-surface text-fg hover:bg-elevated border-border',
    ghost: 'bg-transparent text-fg hover:bg-surface border-transparent',
    danger: 'bg-transparent text-poor-text hover:bg-surface border-border'
  } as const;
</script>

<button
  type="button"
  class={cn(
    'inline-flex shrink-0 items-center justify-center gap-2 rounded-md border px-3 text-sm font-medium',
    'transition-colors duration-(--dur-fast) ease-standard',
    'disabled:pointer-events-none disabled:opacity-50',
    size === 'md' ? 'h-(--control-h)' : 'nido-hit h-(--control-h-sm) px-2 text-xs',
    variants[variant],
    className
  )}
  {...rest}
>
  {@render children?.()}
</button>
