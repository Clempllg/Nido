<script lang="ts">
  import { page } from '$app/state';
  import { PanelLeftClose, Plus, Settings, Store } from '@lucide/svelte';
  import { crossfadePair } from '#lib/motion';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatShortcut, shortcuts } from '#lib/utils/keyboard';
  import { cn } from '#lib/utils/cn';
  import { IconButton, Kbd } from '../ui';
  import SidebarItem from './SidebarItem.svelte';
  import TitlebarDragRegion from './TitlebarDragRegion.svelte';

  const [send, receive] = crossfadePair();
  const pill = { send, receive };

  const inMarketplace = $derived(page.url.pathname.startsWith('/marketplace'));
  const isActiveChat = (id: string) => page.url.pathname === `/chat/${id}`;
  const isNewChat = $derived(page.url.pathname === '/');

  const statusText = $derived(
    runtime.state.kind === 'idle'
      ? t('sidebar.runtime.none')
      : runtime.state.kind === 'loading'
        ? t('sidebar.runtime.loading', { model: runtime.state.model })
        : t('sidebar.runtime.ready', { model: runtime.state.model })
  );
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
              <SidebarItem href="/chat/{chat.id}" active={isActiveChat(chat.id)} {pill}>
                {chat.title}
              </SidebarItem>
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
    <div class="flex items-center gap-2 px-2 py-(--row-py) text-sm text-fg-secondary">
      <span
        aria-hidden="true"
        class={cn(
          'size-2 shrink-0 rounded-full transition-colors duration-(--dur-base) ease-standard',
          runtime.state.kind === 'ready'
            ? 'bg-good'
            : runtime.state.kind === 'loading'
              ? 'bg-fair'
              : 'bg-wont'
        )}
      ></span>
      <span class="min-w-0 flex-1 truncate">{statusText}</span>
    </div>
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
