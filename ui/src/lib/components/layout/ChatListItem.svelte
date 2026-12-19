<script lang="ts">
  import { Pencil, Trash2 } from '@lucide/svelte';
  import type { ChatSummary } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import type { CrossfadePair } from '#lib/motion';
  import { chats } from '#lib/stores/chats.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { IconButton, StatusDot } from '../ui';
  import SidebarItem from './SidebarItem.svelte';

  interface Props {
    chat: ChatSummary;
    active: boolean;
    pill: { send: CrossfadePair[0]; receive: CrossfadePair[1] };
  }

  let { chat, active, pill }: Props = $props();

  let renaming = $state(false);
  let draft = $state('');
  // The hover actions (and their tooltips) only exist while the row is hovered or focused: a
  // history of hundreds of chats must not mount hundreds of tooltip widgets.
  let engaged = $state(false);

  const title = $derived(chat.title || t('sidebar.chat.untitled'));
  // A spinning ring while a reply is being generated, then a filled dot in the accent colour.
  const activity = $derived(
    chat.id in chats.streams ? 'loading' : chat.id in chats.unseen ? 'ready' : 'none'
  );
  function startRename() {
    draft = chat.title;
    renaming = true;
  }

  async function finishRename(save: boolean) {
    if (!renaming) return;
    renaming = false;
    if (save && draft.trim() && draft.trim() !== chat.title) await chats.rename(chat.id, draft);
  }

  // "Rename" from the shared context menu.
  $effect(() => {
    if (ui.chatRenameRequest === chat.id) {
      ui.chatRenameRequest = null;
      startRename();
    }
  });

  function focusOnMount(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
</script>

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
  <div
    class="group relative"
    data-chat-id={chat.id}
    role="presentation"
    onpointerenter={() => (engaged = true)}
    onpointerleave={() => (engaged = false)}
    onfocusin={() => (engaged = true)}
    onfocusout={(e) => {
      if (!e.currentTarget.contains(e.relatedTarget as Node | null)) engaged = false;
    }}
  >
    <SidebarItem href="/chat/{chat.id}" {active} {pill}>
      {title}
      {#snippet trailing()}
        {#if engaged}
          <!-- Match the width of the two sibling buttons and their gap. -->
          <span aria-hidden="true" class="block w-[calc(2*var(--control-h-sm)+--spacing(1.5))]"
          ></span>
        {:else}
          <!-- The title names the dot for pointer users; screen readers get the sr-only text. -->
          <span
            class="inline-flex"
            title={activity === 'ready'
              ? t('sidebar.chat.finished')
              : activity === 'loading'
                ? t('sidebar.chat.generating')
                : undefined}
          >
            <StatusDot
              status={activity}
              tone="accent"
              label={t('sidebar.chat.generating')}
              class="size-3"
            />
          </span>
        {/if}
        {#if activity === 'ready'}<span class="sr-only">{t('sidebar.chat.finished')}</span>{/if}
      {/snippet}
    </SidebarItem>
    {#if engaged}
      <div class="absolute inset-y-0 right-1 flex items-center gap-1.5">
        <IconButton label={t('sidebar.chat.rename')} size="sm" onclick={startRename}>
          <Pencil class="size-3.5" aria-hidden="true" />
        </IconButton>
        <IconButton
          label={t('sidebar.chat.delete')}
          size="sm"
          onclick={() => ui.requestChatDelete(chat)}
        >
          <Trash2 class="size-3.5" aria-hidden="true" />
        </IconButton>
      </div>
    {/if}
  </div>
{/if}
