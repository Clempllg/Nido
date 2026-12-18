<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { Pencil, Trash2 } from '@lucide/svelte';
  import type { ChatSummary } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import type { CrossfadePair } from '#lib/motion';
  import { chats } from '#lib/stores/chats.svelte';
  import { ConfirmDialog, ContextMenu, IconButton, type MenuItem } from '../ui';
  import SidebarItem from './SidebarItem.svelte';

  interface Props {
    chat: ChatSummary;
    active: boolean;
    pill: { send: CrossfadePair[0]; receive: CrossfadePair[1] };
  }

  let { chat, active, pill }: Props = $props();

  let renaming = $state(false);
  let draft = $state('');
  let confirming = $state(false);

  const title = $derived(chat.title || t('sidebar.chat.untitled'));
  const items: MenuItem[] = [
    { label: t('sidebar.chat.rename'), icon: Pencil, onselect: startRename },
    {
      label: t('sidebar.chat.delete'),
      icon: Trash2,
      danger: true,
      onselect: () => (confirming = true)
    }
  ];

  function startRename() {
    draft = chat.title;
    renaming = true;
  }

  async function finishRename(save: boolean) {
    if (!renaming) return;
    renaming = false;
    if (save && draft.trim() && draft.trim() !== chat.title) await chats.rename(chat.id, draft);
  }

  async function remove() {
    confirming = false;
    const wasOpen = active;
    if ((await chats.remove(chat.id)) && wasOpen) await goto(resolve('/'));
  }

  function focusOnMount(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
</script>

<ContextMenu {items}>
  {#if renaming}
    <input
      use:focusOnMount
      bind:value={draft}
      aria-label={t('sidebar.chat.renameLabel')}
      onblur={() => finishRename(true)}
      onkeydown={(e) => {
        if (e.key === 'Enter') void finishRename(true);
        if (e.key === 'Escape') void finishRename(false);
      }}
      class="h-(--control-h) w-full rounded-md border border-border-strong bg-bg px-2 text-sm text-fg"
    />
  {:else}
    <div class="group relative">
      <SidebarItem href="/chat/{chat.id}" {active} {pill}>
        {title}
      </SidebarItem>
      <div
        class="absolute inset-y-0 right-1 flex items-center gap-0.5 opacity-0 transition-opacity duration-(--dur-fast) ease-standard group-focus-within:opacity-100 group-hover:opacity-100"
      >
        <IconButton label={t('sidebar.chat.rename')} size="sm" onclick={startRename}>
          <Pencil class="size-3.5" aria-hidden="true" />
        </IconButton>
        <IconButton label={t('sidebar.chat.delete')} size="sm" onclick={() => (confirming = true)}>
          <Trash2 class="size-3.5" aria-hidden="true" />
        </IconButton>
      </div>
    </div>
  {/if}
</ContextMenu>

<ConfirmDialog
  open={confirming}
  title={t('chat.delete.title')}
  description={t('chat.delete.description', { title })}
  confirmLabel={t('chat.delete.confirm')}
  onconfirm={remove}
  oncancel={() => (confirming = false)}
/>
