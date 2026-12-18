<script lang="ts">
  import { FileCode, X } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import type { CodeSnippet } from '#lib/markdown/snippets';
  import { IconButton } from '../ui';
  import CodeBlock from './CodeBlock.svelte';

  let { snippet, onremove }: { snippet: CodeSnippet; onremove?: () => void } = $props();
  let open = $state(false);
  const title = $derived(snippet.filename ?? t('chat.snippets.pasted'));
</script>

<div class="min-w-0 rounded-md border border-border bg-bg px-2 text-sm">
  <div class="flex min-w-0 items-start">
    <details bind:open class="min-w-0 flex-1">
      <summary class="cursor-pointer rounded-sm py-2 text-fg">
        <FileCode class="inline size-4 text-fg-secondary" aria-hidden="true" />
        <span class="break-all">{title}</span>
      </summary>
      {#if open}
        <div class="max-h-48 overflow-auto">
          <CodeBlock lang={snippet.language} code={snippet.code} />
        </div>
      {/if}
    </details>
    {#if onremove}
      <IconButton label={t('chat.snippets.remove', { name: title })} size="sm" onclick={onremove}>
        <X class="size-3.5" aria-hidden="true" />
      </IconButton>
    {/if}
  </div>
</div>
