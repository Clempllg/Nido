<script lang="ts">
  import { t } from '#lib/i18n/t';
  import type { UiMessage } from '#lib/stores/chats.svelte';
  import MessageItem from './MessageItem.svelte';

  interface Props {
    /** Stored messages. */
    messages: UiMessage[];
    /** The answer being streamed, rendered after the stored ones. */
    live?: UiMessage | null;
  }

  let { messages, live = null }: Props = $props();

  // Only the last stored answer can be regenerated, and not while another one is streaming.
  const lastAnswerId = $derived(
    live ? null : (messages.findLast((m) => m.role === 'assistant')?.id ?? null)
  );
</script>

<div
  role="log"
  aria-label={t('chat.messages.label')}
  aria-live="off"
  class="mx-auto w-full max-w-[760px] px-6 py-4"
>
  {#each messages as message (message.id)}
    <MessageItem {message} canRegenerate={message.id === lastAnswerId} />
  {/each}
  {#if live}
    <MessageItem message={live} />
  {/if}
</div>
