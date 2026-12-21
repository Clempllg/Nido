<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Check, ChevronDown, Copy, Info, RefreshCw } from '@lucide/svelte';
  import { readSnippetMessage } from '#lib/markdown/snippets';
  import { t } from '#lib/i18n/t';
  import { appear } from '#lib/motion';
  import { chats, type UiMessage } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { search } from '#lib/stores/search.svelte';
  import { cn } from '#lib/utils/cn';
  import { presetOf } from '#lib/utils/presets';
  import { IconButton, Menu, Tooltip, type MenuItem } from '../ui';
  import MarkdownContent from './MarkdownContent.svelte';
  import ThinkingStatus from './ThinkingStatus.svelte';
  import ReasoningBlock from './ReasoningBlock.svelte';
  import SnippetCard from './SnippetCard.svelte';
  import SwitchDivider from './SwitchDivider.svelte';

  interface Props {
    message: UiMessage;
    /** True for the last stored answer: offers Regenerate. */
    canRegenerate?: boolean;
  }

  let { message, canRegenerate = false }: Props = $props();

  // Only the data URLs the composer produces are rendered; anything else (a remote URL, an SVG,
  // a script URL) would come from a corrupted or hand-edited history.
  const isSafeImage = (source: string) =>
    source.startsWith('data:image/png;base64,') || source.startsWith('data:image/jpeg;base64,');

  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const userContent = $derived(
    message.role === 'user' ? readSnippetMessage(message.content) : null
  );
  const model = $derived(models.items.find((m) => m.id === message.modelId));
  const info = $derived.by(() => {
    if (message.role !== 'assistant' || !message.optionsSnapshot) return null;
    // Models of an external provider have no quantization or size on record.
    if (!model && chats.providerId && message.modelId) {
      const ext = {
        model: message.modelId,
        preset: t(`options.presets.${presetOf(message.optionsSnapshot)}`)
      };
      return t('chat.infoExternal', ext);
    }
    if (!model) return null;
    const params = {
      model: model.displayName,
      quant: model.quant,
      preset: t(`options.presets.${presetOf(message.optionsSnapshot)}`)
    };
    return t('chat.info', params);
  });
  const thinking = $derived(!!message.streaming && !!message.reasoning && !message.content);
  const matched = $derived(search.activeMessageId === message.id);
  // "Regenerate with..." lists the other installed models.
  const alternatives = $derived<MenuItem[]>(
    models.items
      .filter((m) => m.available && m.id !== message.modelId)
      .map((m) => ({
        label: `${m.displayName} · ${m.quant}`,
        onselect: () => void chats.regenerate(message.id, m.id)
      }))
  );
  const regenerateItems = $derived<MenuItem[]>(
    alternatives.length > 0
      ? alternatives
      : [{ label: t('chat.regenerateNoModels'), disabled: true, onselect: () => {} }]
  );

  onDestroy(() => clearTimeout(timer));

  async function copy() {
    try {
      await navigator.clipboard.writeText(message.content);
    } catch {
      return;
    }
    copied = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied = false), 1500);
  }
</script>

{#if message.role === 'event'}
  <SwitchDivider model={message.content} />
{:else if message.role === 'user'}
  <div
    use:appear
    data-message-id={message.id}
    class="group nido-message my-4 flex justify-end"
    aria-current={matched ? 'location' : undefined}
  >
    <div
      class={cn(
        'min-w-0 max-w-[85%] rounded-lg bg-surface px-4 py-2 text-base break-words whitespace-pre-wrap text-fg',
        matched && 'nido-match'
      )}
    >
      {#each message.documents ?? [] as document, index (index)}
        <p class="mb-1 text-sm text-fg-secondary">
          {t('chat.composer.attachedDocument', { name: document.name })}
        </p>
      {/each}
      {#each message.images ?? [] as image, index (index)}
        {#if isSafeImage(image)}
          <img
            src={image}
            alt={t('chat.composer.attachedImage', { n: index + 1 })}
            class="mb-1 max-h-60 max-w-full rounded-md object-contain"
          />
        {:else}
          <span class="mb-1 block text-xs text-fg-secondary">{t('chat.imageUnavailable')}</span>
        {/if}
      {/each}
      <span class="sr-only">{t('chat.messages.you')}: </span>{userContent?.text}
      {#if userContent?.snippets.length}
        <div class="grid min-w-0 gap-2" class:mt-2={!!userContent.text}>
          {#each userContent.snippets as snippet, i (i)}
            <SnippetCard {snippet} />
          {/each}
        </div>
      {/if}
    </div>
  </div>
{:else}
  <article
    use:appear
    data-message-id={message.id}
    class={cn(
      'group nido-answer my-4 text-base text-fg',
      !message.streaming && 'nido-message',
      matched && 'nido-match'
    )}
    aria-label={t('chat.messages.assistant')}
    aria-current={matched ? 'location' : undefined}
    aria-busy={message.streaming ? 'true' : undefined}
  >
    {#if message.reasoning}
      <ReasoningBlock
        text={message.reasoning}
        live={thinking}
        durationMs={message.reasoningMs ?? undefined}
      />
    {/if}
    {#if message.content}
      <MarkdownContent
        source={message.content}
        lazy={!message.streaming}
        streaming={!!message.streaming}
      />
    {:else if message.streaming && !message.reasoning}
      <ThinkingStatus class="text-sm" />
    {/if}
    {#if message.status === 'stopped'}
      <p class="mt-1 text-xs text-fg-secondary">{t('chat.stopped')}</p>
    {:else if message.status === 'error'}
      <p role="alert" class="mt-1 text-xs text-poor-text">{t('chat.failed')}</p>
    {/if}
    {#if !message.streaming && message.status === 'complete' && message.tokensPerSecond != null && Number.isFinite(message.tokensPerSecond) && message.tokensPerSecond > 0}
      <p class="mt-1 text-xs text-fg-secondary tabular-nums">
        {t('chat.generationSpeed', { speed: message.tokensPerSecond.toFixed(1) })}
      </p>
    {/if}
    {#if message.documents?.length}
      <details class="mt-2 text-sm text-fg-secondary">
        <summary class="cursor-pointer font-medium">{t('chat.documentSources.title')}</summary>
        <ul class="mt-1 flex flex-col gap-2">
          {#each message.documents as document, index (index)}
            {#each document.sections as section, sectionIndex (sectionIndex)}
              <li class="rounded-md bg-surface px-3 py-2">
                <p class="font-medium break-words text-fg">
                  {section.page === null
                    ? document.name
                    : t('chat.documentSources.page', { name: document.name, page: section.page })}
                </p>
                <p class="mt-1 break-words whitespace-pre-wrap">{section.text}</p>
              </li>
            {/each}
          {/each}
        </ul>
      </details>
    {/if}
    {#if message.promptTokenCount != null || message.generatedTokenCount != null}
      <ul
        class="mt-1 flex flex-wrap gap-x-3 text-xs text-fg-secondary tabular-nums opacity-0 transition-opacity duration-(--dur-fast) ease-standard group-focus-within:opacity-100 group-hover:opacity-100"
        aria-label={t('chat.tokenUsage')}
      >
        {#if message.promptTokenCount != null}
          <li>
            {t('chat.promptTokens', { count: message.promptTokenCount.toLocaleString('en') })}
          </li>
        {/if}
        {#if message.generatedTokenCount != null}
          <li>
            {t('chat.generatedTokens', { count: message.generatedTokenCount.toLocaleString('en') })}
          </li>
        {/if}
      </ul>
    {/if}
    {#if !message.streaming}
      <div
        role="group"
        aria-label={t('chat.actions')}
        class="mt-1 flex items-center gap-1.5 opacity-0 transition-opacity duration-(--dur-fast) ease-standard group-focus-within:opacity-100 group-hover:opacity-100"
      >
        <IconButton label={copied ? t('chat.copied') : t('chat.copy')} size="sm" onclick={copy}>
          {#if copied}
            <Check class="size-3.5" aria-hidden="true" />
          {:else}
            <Copy class="size-3.5" aria-hidden="true" />
          {/if}
        </IconButton>
        {#if canRegenerate}
          <IconButton
            label={t('chat.regenerate')}
            size="sm"
            disabled={chats.generating}
            onclick={() => chats.regenerate(message.id)}
          >
            <RefreshCw class="size-3.5" aria-hidden="true" />
          </IconButton>
          <Menu items={regenerateItems} align="start">
            {#snippet trigger({ props })}
              <IconButton
                label={t('chat.regenerateMenu')}
                size="sm"
                disabled={chats.generating}
                {...props}
              >
                <ChevronDown class="size-3.5" aria-hidden="true" />
              </IconButton>
            {/snippet}
          </Menu>
        {/if}
        {#if info}
          <Tooltip content={info}>
            {#snippet trigger({ props })}
              <button
                type="button"
                {...props}
                aria-label={info}
                class="nido-hit inline-flex size-(--control-h-sm) items-center justify-center rounded-md text-fg-secondary hover:bg-surface hover:text-fg"
              >
                <Info class="size-3.5" aria-hidden="true" />
              </button>
            {/snippet}
          </Tooltip>
        {/if}
      </div>
    {/if}
  </article>
{/if}
