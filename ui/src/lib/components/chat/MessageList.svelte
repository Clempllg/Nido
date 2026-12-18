<script lang="ts">
  import { t } from '#lib/i18n/t';
  import type { UiMessage } from '#lib/stores/chats.svelte';
  import MessageItem from './MessageItem.svelte';

  let { messages }: { messages: UiMessage[] } = $props();
</script>

<div
  role="log"
  aria-label={t('chat.messages.label')}
  aria-live="off"
  class="mx-auto w-full max-w-[760px] px-6 py-4"
>
  {#each messages as message (message.id)}
    <MessageItem {message} />
  {/each}
</div>
