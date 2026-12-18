<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import { goto, onNavigate } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { Tooltip } from 'bits-ui';
  import { isTauri, onMenuAction, setNativeTheme, type MenuAction } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { t } from '#lib/i18n/t';
  import { fadeSlide, navigateWithTransition, reduced, supportsViewTransitions } from '#lib/motion';
  import { SettingsModal } from '#lib/components/settings';
  import { AppShell } from '#lib/components/layout';
  import { Toaster } from '#lib/components/ui';
  import { applyAppearance } from '#lib/stores/appearance';
  import { reducedTransparency } from '#lib/stores/transparency.svelte';
  import { chats } from '#lib/stores/chats.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { hardware } from '#lib/stores/hardware.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { providers } from '#lib/stores/providers.svelte';
  import { search } from '#lib/stores/search.svelte';
  import { settings } from '#lib/stores/settings.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { findShortcut, type ShortcutId } from '#lib/utils/keyboard';

  let { children } = $props();

  const spaceOf = (pathname: string) => pathname.split('/')[1] ?? '';
  const space = $derived(spaceOf(page.url.pathname));
  // Without the View Transitions API, route changes fall back to a keyed fadeSlide.
  const fallbackTransition = !supportsViewTransitions();

  settings.onError((error) => ui.toast(errorMessage(error), 'error'));

  // Appearance and motion follow the settings live.
  $effect(() => {
    applyAppearance(
      document.documentElement,
      settings.value,
      reduced.current,
      reducedTransparency.current
    );
  });

  $effect(() => {
    const theme = settings.value.appearance.theme;
    void setNativeTheme(theme === 'system' ? null : theme).catch(() => {});
  });

  onNavigate((navigation) => {
    // Moves inside one space (e.g. marketplace tabs, chat to chat) animate locally.
    if (
      navigation.from &&
      navigation.to &&
      spaceOf(navigation.from.url.pathname) === spaceOf(navigation.to.url.pathname)
    ) {
      return;
    }
    return navigateWithTransition(navigation);
  });

  const actions: Partial<Record<ShortcutId, () => void>> = {
    newChat: () => void goto(resolve('/')),
    marketplace: () => void goto(resolve('/marketplace/recommended')),
    settings: () => ui.openSettings(),
    toggleSidebar: () => ui.toggleSidebar(),
    find: () => {
      if (ui.sidebarCollapsed) ui.toggleSidebar();
      search.show();
    },
    deleteChat: () => {
      if (page.url.pathname.startsWith('/chat/')) ui.deleteChatRequests++;
    },
    modelPicker: () => {
      if (page.url.pathname.startsWith('/chat/')) ui.modelPickerOpen = !ui.modelPickerOpen;
    }
  };

  function run(id: ShortcutId): boolean {
    // Stopping is only claimed while an answer is streaming, so Esc keeps closing overlays.
    if (id === 'stopGeneration') {
      // Esc closes an open search field first.
      if (!chats.generating) return false;
      void chats.stop();
      return true;
    }
    const action = actions[id];
    if (!action) return false;
    action();
    return true;
  }

  function onKeydown(event: KeyboardEvent) {
    const id = findShortcut(event, isTauri());
    if (id && run(id)) event.preventDefault();
  }

  const menuActions: Record<MenuAction, ShortcutId> = {
    settings: 'settings',
    new_chat: 'newChat',
    marketplace: 'marketplace',
    toggle_sidebar: 'toggleSidebar'
  };

  onMount(() => {
    let unlisten: (() => void) | undefined;
    void (async () => {
      await settings.load();
      ui.restore();
      void hardware.load();
      void models.refresh();
      void providers.refresh();
      void downloads.init();
      void runtime.init();
      void chats.refreshList();
    })();
    void onMenuAction((action) => run(menuActions[action])).then((fn) => (unlisten = fn));
    return () => unlisten?.();
  });
</script>

<svelte:window onkeydown={onKeydown} />
<svelte:head>
  <title>{t('app.name')}</title>
</svelte:head>

<Tooltip.Provider delayDuration={400}>
  {#if settings.loaded}
    <AppShell>
      {#if fallbackTransition}
        <div class="grid min-h-0 flex-1">
          {#key space}
            <div
              in:fadeSlide={{ y: 8 }}
              out:fadeSlide={{ y: 0, duration: 100 }}
              class="col-start-1 row-start-1 flex min-h-0 flex-col"
            >
              {@render children()}
            </div>
          {/key}
        </div>
      {:else}
        {@render children()}
      {/if}
    </AppShell>
    <SettingsModal />
    <Toaster />
  {/if}
</Tooltip.Provider>
