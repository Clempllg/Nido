<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import ChatEmpty from '#lib/components/chat/ChatEmpty.svelte';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';

  // "New chat" opens a fresh conversation right away; with nothing installed it shows the
  // call to action instead.
  let redirecting = $state(true);

  onMount(async () => {
    if (!models.loaded) await models.refresh();
    if (!models.items.some((m) => m.available)) {
      redirecting = false;
      return;
    }
    const id = await chats.create();
    if (id) await goto(resolve(`/chat/${id}` as '/'), { replaceState: true });
    else redirecting = false;
  });
</script>

{#if !redirecting}
  <ChatEmpty />
{/if}
