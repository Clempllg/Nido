<script lang="ts">
  import type { Snippet } from 'svelte';
  import { resolve } from '$app/paths';
  import type { CrossfadePair } from '#lib/motion';
  import { cn } from '#lib/utils/cn';
  import { titleWhenTruncated } from '#lib/utils/truncation';

  interface Props {
    href: string;
    active?: boolean;
    /** Crossfade pair so the active pill slides between items. */
    pill: { send: CrossfadePair[0]; receive: CrossfadePair[1] };
    icon?: Snippet;
    children: Snippet;
    trailing?: Snippet;
  }

  // Hrefs are plain path strings built by the caller; `resolve` only applies the base path.
  let { href, active = false, pill, icon, children, trailing }: Props = $props();
</script>

<a
  href={resolve(href as '/')}
  aria-current={active ? 'page' : undefined}
  class={cn(
    'relative flex items-center gap-2 rounded-md px-2 py-(--row-py) text-sm',
    'transition-colors duration-(--dur-fast) ease-standard',
    active ? 'text-fg' : 'text-fg-secondary hover:bg-surface hover:text-fg'
  )}
>
  {#if active}
    <span
      aria-hidden="true"
      class="absolute inset-0 -z-0 rounded-md bg-accent-subtle"
      in:pill.receive={{ key: 'sidebar-pill' }}
      out:pill.send={{ key: 'sidebar-pill' }}
    ></span>
  {/if}
  {#if icon}
    <span class={cn('relative shrink-0', active && 'text-accent-text')}>{@render icon()}</span>
  {/if}
  <span use:titleWhenTruncated class="relative min-w-0 flex-1 truncate">{@render children()}</span>
  {#if trailing}
    <span class="relative shrink-0">{@render trailing()}</span>
  {/if}
</a>
