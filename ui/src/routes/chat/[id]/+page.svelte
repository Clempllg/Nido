<script lang="ts">
  import { page } from '$app/state';
  import ChatEmpty from '#lib/components/chat/ChatEmpty.svelte';
  import ChatView from '#lib/components/chat/ChatView.svelte';
  import { PageHeader } from '#lib/components/layout';
  import { Button, Skeleton } from '#lib/components/ui';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { errorMessage } from '#lib/i18n/errors';
  import { t } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { providers } from '#lib/stores/providers.svelte';

  const id = $derived(page.params.id ?? '');

  $effect(() => {
    if (id) void chats.open(id);
  });

  const noModels = $derived(
    models.loaded &&
      providers.loaded &&
      !models.items.some((m) => m.available) &&
      providers.enabled.length === 0
  );
</script>

{#if chats.current && chats.current.chat.id === id}
  {#if noModels && chats.messages.length === 0}
    <ChatEmpty />
  {:else}
    <ChatView />
  {/if}
{:else if chats.loadError}
  <PageHeader />
  <div role="alert" class="m-6 flex flex-col items-start gap-3 rounded-lg bg-surface p-4">
    {#if chats.loadError.code === 'NotFound'}
      <p class="text-sm text-fg">{t('chat.notFound')}</p>
      <Button onclick={() => goto(resolve('/'))}>{t('sidebar.newChat')}</Button>
    {:else}
      <p class="text-sm font-medium text-fg">{t('chat.loadFailed.title')}</p>
      <p class="text-sm text-fg-secondary">{errorMessage(chats.loadError)}</p>
      <Button onclick={() => chats.open(id)}>{t('chat.loadFailed.retry')}</Button>
    {/if}
  </div>
{:else}
  <PageHeader />
  <div class="mx-auto flex w-full max-w-[760px] flex-col gap-3 p-6" aria-busy="true">
    <Skeleton class="h-6 w-1/2" />
    <Skeleton class="h-24 w-full" />
    <span class="sr-only">{t('chat.loading')}</span>
  </div>
{/if}
