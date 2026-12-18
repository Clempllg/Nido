<script lang="ts">
  import { Check, Copy, Info } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { appear } from '#lib/motion';
  import type { UiMessage } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { presetOf } from '#lib/utils/presets';
  import { IconButton, Tooltip } from '../ui';
  import MarkdownContent from './MarkdownContent.svelte';
  import ReasoningBlock from './ReasoningBlock.svelte';
  import SwitchDivider from './SwitchDivider.svelte';

  let { message }: { message: UiMessage } = $props();

  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const model = $derived(models.items.find((m) => m.id === message.modelId));
  const info = $derived.by(() => {
    if (message.role !== 'assistant' || !model || !message.optionsSnapshot) return null;
    const params = {
      model: model.displayName,
      quant: model.quant,
      preset: t(`options.presets.${presetOf(message.optionsSnapshot)}`)
    };
    return message.tokensPerSecond
      ? t('chat.info', { ...params, speed: Math.round(message.tokensPerSecond) })
      : t('chat.infoNoSpeed', params);
  });
  const thinking = $derived(!!message.streaming && !!message.reasoning && !message.content);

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
  <div use:appear class="group my-4 flex justify-end">
    <div
      class="max-w-[85%] rounded-lg bg-surface px-4 py-2 text-base break-words whitespace-pre-wrap text-fg"
    >
      {message.content}
    </div>
  </div>
{:else}
  <article
    use:appear
    class="group my-4 text-base text-fg"
    aria-label={t('chat.messages.assistant')}
  >
    {#if message.reasoning}
      <ReasoningBlock
        text={message.reasoning}
        live={thinking}
        durationMs={message.streaming ? message.reasoningMs : undefined}
      />
    {/if}
    {#if message.content}
      <MarkdownContent source={message.content} />
    {:else if message.streaming && !message.reasoning}
      <span class="nido-caret" aria-hidden="true"></span>
    {/if}
    {#if message.status === 'stopped'}
      <p class="mt-1 text-xs text-fg-secondary">{t('chat.stopped')}</p>
    {:else if message.status === 'error'}
      <p role="alert" class="mt-1 text-xs text-poor-text">{t('chat.failed')}</p>
    {/if}
    {#if !message.streaming}
      <div
        class="mt-1 flex items-center gap-0.5 opacity-0 transition-opacity duration-(--dur-fast) ease-standard group-focus-within:opacity-100 group-hover:opacity-100"
      >
        <IconButton label={copied ? t('chat.copied') : t('chat.copy')} size="sm" onclick={copy}>
          {#if copied}
            <Check class="size-3.5" aria-hidden="true" />
          {:else}
            <Copy class="size-3.5" aria-hidden="true" />
          {/if}
        </IconButton>
        {#if info}
          <Tooltip content={info}>
            {#snippet trigger({ props })}
              <button
                type="button"
                {...props}
                aria-label={info}
                class="inline-flex size-(--control-h-sm) items-center justify-center rounded-md text-fg-secondary hover:bg-surface hover:text-fg"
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
