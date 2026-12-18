<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { PanelLeftClose, Plus, Settings, Store } from '@lucide/svelte';
  import { crossfadePair } from '#lib/motion';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatShortcut, shortcuts } from '#lib/utils/keyboard';
  import { cn } from '#lib/utils/cn';
  import { IconButton, Kbd } from '../ui';
  import ChatListItem from './ChatListItem.svelte';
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

  <div class="mt-2 min-h-0 flex-1 overflow-y-auto px-3 pb-2">
    {#each chats.groups as group (group.id)}
      <section class="mt-3 first:mt-1">
        <h2 class="px-2 pb-1 text-xs font-medium text-fg-secondary">
          {t(`sidebar.groups.${group.id}` as MessageKey)}
        </h2>
        <ul class="flex flex-col gap-0.5">
          {#each group.items as chat (chat.id)}
            <li>
              <ChatListItem {chat} active={isActiveChat(chat.id)} {pill} />
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  </div>

  <div class="flex flex-col gap-0.5 border-t border-border px-3 py-2">
    <SidebarItem href="/marketplace/recommended" active={inMarketplace} {pill}>
      {#snippet icon()}<Store class="size-4" aria-hidden="true" />{/snippet}
      {t('sidebar.marketplace')}
      {#snippet trailing()}<Kbd>{formatShortcut(shortcuts.marketplace[0])}</Kbd>{/snippet}
    </SidebarItem>
  </div>

  <div class="flex flex-col gap-1 border-t border-border px-3 py-2">
    <button
      type="button"
      onclick={openPicker}
      aria-label={t('sidebar.runtime.open')}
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
