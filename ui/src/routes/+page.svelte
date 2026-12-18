<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import ChatEmpty from '#lib/components/chat/ChatEmpty.svelte';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { providers } from '#lib/stores/providers.svelte';

  // "New chat" opens a fresh conversation right away; with nothing installed and no provider
  // connected it shows the call to action instead.
  let redirecting = $state(true);

  onMount(async () => {
    if (!models.loaded) await models.refresh();
    if (!providers.loaded) await providers.refresh();
    const external = providers.enabled[0];
    if (!models.items.some((m) => m.available) && !external) {
      redirecting = false;
      return;
    }
    // Without an installed model, start on the first connected provider.
    const id = models.items.some((m) => m.available)
      ? await chats.create()
      : await chats.create(undefined, external!.id);
    if (id) await goto(resolve(`/chat/${id}` as '/'), { replaceState: true });
    else redirecting = false;
  });
</script>

{#if !redirecting}
  <ChatEmpty />
{/if}
