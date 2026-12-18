<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import {
    Download,
    MessageSquare,
    PanelLeftClose,
    Pencil,
    Plus,
    Settings,
    Store,
    Trash2
  } from '@lucide/svelte';
  import { crossfadePair } from '#lib/motion';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { errorMessage } from '#lib/i18n/errors';
  import { chats } from '#lib/stores/chats.svelte';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { search } from '#lib/stores/search.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatShortcut, shortcuts } from '#lib/utils/keyboard';
  import { cn } from '#lib/utils/cn';
  import {
    Button,
    ConfirmDialog,
    ContextMenu,
    IconButton,
    Kbd,
    Skeleton,
    type MenuItem
  } from '../ui';
  import ChatListItem from './ChatListItem.svelte';
  import SearchResults from './SearchResults.svelte';
  import SidebarSearch from './SidebarSearch.svelte';
  import SidebarItem from './SidebarItem.svelte';
  import TitlebarDragRegion from './TitlebarDragRegion.svelte';

  const [send, receive] = crossfadePair();
  const pill = { send, receive };

  const inMarketplace = $derived(page.url.pathname.startsWith('/marketplace'));
  const isActiveChat = (id: string) => page.url.pathname === `/chat/${id}`;
  const isNewChat = $derived(page.url.pathname === '/');

  const modelName = $derived(
    (id: string | null) => models.items.find((m) => m.id === id)?.displayName ?? id ?? ''
  );
  const statusText = $derived.by(() => {
    const s = runtime.state;
    if (s.kind === 'idle') return t('sidebar.runtime.none');
    if (s.kind === 'loading') return t('sidebar.runtime.loading', { model: modelName(s.modelId) });
    if (s.kind === 'ready') return t('sidebar.runtime.ready', { model: modelName(s.modelId) });
    return t('sidebar.runtime.error', { model: modelName(s.modelId) });
  });

  // One context menu serves every chat row: it is built for the row that was right-clicked
  // (a menu widget per row made a long history slow to mount).
  let menuChatId = $state<string | null>(null);
  const menuChat = $derived(chats.find(menuChatId ?? ''));
  const chatMenu = $derived<MenuItem[]>(
    menuChat
      ? [
          {
            label: t('sidebar.chat.rename'),
            icon: Pencil,
            onselect: () => (ui.chatRenameRequest = menuChat.id)
          },
          {
            label: t('sidebar.chat.delete'),
            icon: Trash2,
            danger: true,
            onselect: () => ui.requestChatDelete(menuChat)
          }
        ]
      : []
  );

  function onRowContextMenu(event: MouseEvent) {
    const id = (event.target as Element).closest('[data-chat-id]')?.getAttribute('data-chat-id');
    if (id) {
      menuChatId = id;
    } else {
      // Not on a chat: leave the default behavior and do not open the chat menu.
      event.stopPropagation();
    }
  }

  const pendingTitle = $derived(ui.chatPendingDelete?.title || t('sidebar.chat.untitled'));

  async function confirmDelete() {
    const pending = ui.chatPendingDelete;
    ui.chatPendingDelete = null;
    if (!pending) return;
    const wasOpen = isActiveChat(pending.id);
    if ((await chats.remove(pending.id)) && wasOpen) await goto(resolve('/'));
  }

  // Opens the model picker of the current chat (starting one when needed).
  async function openPicker() {
    if (!page.url.pathname.startsWith('/chat/')) await goto(resolve('/'));
    ui.modelPickerOpen = true;
  }
</script>

<nav aria-label={t('sidebar.label')} class="flex h-full w-(--sidebar-width) flex-col text-fg">
  <TitlebarDragRegion class="justify-end pr-3">
    <IconButton label={t('sidebar.collapse')} size="sm" onclick={() => ui.toggleSidebar()}>
      <PanelLeftClose class="size-4" aria-hidden="true" />
    </IconButton>
  </TitlebarDragRegion>

  <div class="flex flex-col gap-0.5 px-3">
    <SidebarItem href="/" active={isNewChat} {pill}>
      {#snippet icon()}<Plus class="size-4" aria-hidden="true" />{/snippet}
      {t('sidebar.newChat')}
      {#snippet trailing()}<Kbd>{formatShortcut(shortcuts.newChat[0])}</Kbd>{/snippet}
    </SidebarItem>
  </div>

  <div class="mt-1 px-3">
    <SidebarSearch />
  </div>

  <div class="mt-2 min-h-0 flex-1 overflow-y-auto px-3 pb-2">
    {#if search.open}
      <SearchResults />
    {:else if !chats.loaded}
      <div class="flex flex-col gap-2 px-2 py-2" aria-busy="true">
        <Skeleton class="h-7 w-full" />
        <Skeleton class="h-7 w-5/6" />
        <Skeleton class="h-7 w-2/3" />
        <span class="sr-only">{t('sidebar.loading')}</span>
      </div>
    {:else if chats.listError}
      <div role="alert" class="flex flex-col items-start gap-2 px-2 py-3 text-sm text-fg-secondary">
        <p>{t('sidebar.loadError')} {errorMessage(chats.listError)}</p>
        <Button size="sm" onclick={() => chats.refreshList()}>{t('common.retry')}</Button>
      </div>
    {:else if chats.items.length === 0}
      <div class="flex flex-col items-center gap-2 px-3 py-8 text-center">
        <MessageSquare class="size-6 text-fg-secondary" aria-hidden="true" />
        <p class="text-sm font-medium text-fg">{t('sidebar.noChats')}</p>
        <p class="text-xs text-fg-secondary">{t('sidebar.noChatsHint')}</p>
      </div>
    {:else}
      <ContextMenu items={chatMenu}>
        <div oncontextmenucapture={onRowContextMenu} role="presentation">
          {#each chats.groups as group (group.id)}
            <section class="mt-3 first:mt-1">
              <h2 class="px-2 pb-1 text-xs font-medium text-fg-secondary">
                {t(`sidebar.groups.${group.id}` as MessageKey)}
              </h2>
              <ul class="flex flex-col gap-0.5">
                {#each group.items as chat (chat.id)}
                  <li class="nido-row">
                    <ChatListItem {chat} active={isActiveChat(chat.id)} {pill} />
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
        </div>
      </ContextMenu>
    {/if}
  </div>

  <div class="flex flex-col gap-0.5 border-t border-border px-3 py-2">
    <SidebarItem href="/marketplace/recommended" active={inMarketplace} {pill}>
      {#snippet icon()}<Store class="size-4" aria-hidden="true" />{/snippet}
      {t('sidebar.marketplace')}
      {#snippet trailing()}<Kbd>{formatShortcut(shortcuts.marketplace[0])}</Kbd>{/snippet}
    </SidebarItem>
    {#if downloads.activeCount > 0}
      <SidebarItem href="/marketplace/installed" active={false} {pill}>
        {#snippet icon()}<Download class="size-4" aria-hidden="true" />{/snippet}
        {t('sidebar.downloads', { count: downloads.activeCount })}
      </SidebarItem>
    {/if}
  </div>

  <div class="flex flex-col gap-1 border-t border-border px-3 py-2">
    <button
      type="button"
      onclick={openPicker}
      aria-label="{statusText}. {t('sidebar.runtime.open')}"
      class="flex items-center gap-2 rounded-md px-2 py-(--row-py) text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
    >
      <span
        aria-hidden="true"
        class={cn(
          'size-2 shrink-0 rounded-full transition-colors duration-(--dur-base) ease-standard',
          runtime.state.kind === 'ready'
            ? 'bg-good'
            : runtime.state.kind === 'loading'
              ? 'bg-fair'
              : runtime.state.kind === 'error'
                ? 'bg-poor'
                : 'bg-wont'
        )}
      ></span>
      <span class="min-w-0 flex-1 truncate text-left">{statusText}</span>
    </button>
    <button
      type="button"
      onclick={() => ui.openSettings()}
      class="flex items-center gap-2 rounded-md px-2 py-(--row-py) text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
    >
      <Settings class="size-4 shrink-0" aria-hidden="true" />
      <span class="flex-1 text-left">{t('sidebar.settings')}</span>
      <Kbd>{formatShortcut(shortcuts.settings[0])}</Kbd>
    </button>
  </div>
</nav>

<ConfirmDialog
  open={ui.chatPendingDelete !== null}
  title={t('chat.delete.title')}
  description={t('chat.delete.description', { title: pendingTitle })}
  confirmLabel={t('chat.delete.confirm')}
  onconfirm={confirmDelete}
  oncancel={() => (ui.chatPendingDelete = null)}
/>
