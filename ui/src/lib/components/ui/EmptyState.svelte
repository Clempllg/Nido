<script lang="ts">
  import type { Snippet } from 'svelte';
  import { appear } from '#lib/motion';
  import { cn } from '#lib/utils/cn';

  interface Props {
    title: string;
    description?: string;
    icon?: Snippet;
    action?: Snippet;
    class?: string;
  }

  let { title, description, icon, action, class: className }: Props = $props();
</script>

<div
  use:appear
  class={cn('mx-auto flex max-w-sm flex-col items-center gap-3 px-6 py-12 text-center', className)}
>
  {#if icon}
    <div class="flex size-14 items-center justify-center rounded-xl bg-surface text-fg-secondary">
      {@render icon()}
    </div>
  {/if}
  <h2 class="text-lg font-semibold text-fg">{title}</h2>
  {#if description}
    <p class="text-sm text-fg-secondary">{description}</p>
  {/if}
  {#if action}
    <div class="mt-2">{@render action()}</div>
  {/if}
</div>
