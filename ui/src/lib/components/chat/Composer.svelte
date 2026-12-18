<script lang="ts">
  import type { Snippet } from 'svelte';
  import { ArrowUp, Square } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { cn } from '#lib/utils/cn';
  import { formatShortcut, shortcuts } from '#lib/utils/keyboard';
  import { IconButton } from '../ui';

  interface Props {
    /** Disables the input and explains why. */
    disabledReason?: string | null;
    /** Rendered next to the reason (e.g. a "Load model" button). */
    reasonAction?: Snippet;
    placeholder: string;
    generating: boolean;
    /** Controls on the left of the bottom row (model picker, options). */
    controls?: Snippet;
    onsend: (text: string) => void;
    onstop: () => void;
  }

  let {
    disabledReason = null,
    reasonAction,
    placeholder,
    generating,
    controls,
    onsend,
    onstop
  }: Props = $props();

  const MAX_LINES = 10;

  let value = $state('');
  let input = $state<HTMLTextAreaElement>();
  const canSend = $derived(!disabledReason && value.trim().length > 0 && !generating);

  /** Grows the textarea from 1 to 10 lines, then scrolls. */
  function resize() {
    if (!input) return;
    input.style.height = 'auto';
    const line = parseFloat(getComputedStyle(input).lineHeight) || 20;
    input.style.height = `${Math.min(input.scrollHeight, line * MAX_LINES)}px`;
  }

  $effect(() => {
    void value;
    resize();
  });

  function submit() {
    if (!canSend) return;
    const text = value;
    value = '';
    onsend(text);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      submit();
    }
  }

  /** Lets the page focus the composer, e.g. after picking a model. */
  export function focus() {
    input?.focus();
  }
</script>

<div
  class={cn(
    'rounded-xl border border-border bg-surface transition-colors duration-(--dur-fast) ease-standard',
    'focus-within:border-accent-text focus-within:ring-1 focus-within:ring-accent-text'
  )}
>
  {#if disabledReason}
    <div class="flex items-center gap-3 px-4 pt-3 text-sm text-fg-secondary" data-testid="reason">
      <span class="min-w-0 flex-1">{disabledReason}</span>
      {@render reasonAction?.()}
    </div>
  {/if}
  <textarea
    bind:this={input}
    bind:value
    {onkeydown}
    rows="1"
    disabled={!!disabledReason}
    {placeholder}
    aria-label={t('chat.composer.label')}
    class="block max-h-60 w-full resize-none bg-transparent px-4 pt-3 pb-1 text-base text-fg outline-none placeholder:text-fg-secondary disabled:opacity-50 nido-bare-focus"
  ></textarea>
  <div class="flex items-center gap-1 px-2 pb-2">
    <div class="flex min-w-0 flex-1 items-center gap-1">{@render controls?.()}</div>
    {#if generating}
      <IconButton
        label="{t('chat.composer.stop')} ({formatShortcut(shortcuts.stopGeneration[0])})"
        onclick={onstop}
        class="bg-fg text-bg hover:bg-fg hover:text-bg"
      >
        <Square class="size-3.5 fill-current" aria-hidden="true" />
      </IconButton>
    {:else}
      <IconButton
        label={t('chat.composer.send')}
        disabled={!canSend}
        onclick={submit}
        class={canSend ? 'bg-accent text-accent-fg hover:bg-accent-hover hover:text-accent-fg' : ''}
      >
        <ArrowUp class="size-4" aria-hidden="true" />
      </IconButton>
    {/if}
  </div>
</div>
