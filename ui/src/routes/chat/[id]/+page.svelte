<script lang="ts">
  import { page } from '$app/state';
  import ChatEmpty from '#lib/components/chat/ChatEmpty.svelte';
  import { t } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';

  const chat = $derived(chats.find(page.params.id ?? ''));
</script>

<ChatEmpty title={chat?.title ?? t('chat.untitled')} greeting={t('chat.placeholderTitle')} />
