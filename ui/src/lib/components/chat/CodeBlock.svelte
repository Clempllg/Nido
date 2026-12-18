<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Check, Copy } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { highlight } from '#lib/markdown/highlight';
  import { IconButton } from '../ui';

  interface Props {
    lang: string;
    code: string;
  }

  let { lang, code }: Props = $props();

  let html = $state<string | null>(null);
  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  // Highlight lazily; stale results (the block kept growing while streaming) are dropped.
  $effect(() => {
    const source = code;
    const label = lang;
    let current = true;
    void highlight(source, label).then((result) => {
      if (current) html = result;
    });
    return () => (current = false);
  });

  onDestroy(() => clearTimeout(timer));

  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
    } catch {
      return;
    }
    copied = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied = false), 1500);
  }
</script>

<div
  class="my-3 overflow-hidden rounded-md border border-border bg-surface"
  data-testid="code-block"
>
  <div
    class="flex items-center justify-between border-b border-border px-3 py-1 text-xs text-fg-secondary"
  >
    <span class="font-mono">{lang || 'text'}</span>
    <IconButton label={copied ? t('chat.copied') : t('chat.copyCode')} size="sm" onclick={copy}>
      {#if copied}
        <Check class="size-3.5" aria-hidden="true" />
      {:else}
        <Copy class="size-3.5" aria-hidden="true" />
      {/if}
    </IconButton>
  </div>
  {#if html}
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- shiki escapes the code itself -->
    <div class="nido-code overflow-x-auto p-3 text-sm">{@html html}</div>
  {:else}
    <div class="nido-code overflow-x-auto p-3">
      <pre class="font-mono text-sm"><code>{code}</code></pre>
    </div>
  {/if}
</div>
