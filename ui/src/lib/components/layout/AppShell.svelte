<script lang="ts">
  import type { Snippet } from 'svelte';
  import { appear } from '#lib/motion';
  import { t } from '#lib/i18n/t';
  import { ui } from '#lib/stores/ui.svelte';
  import Sidebar from './Sidebar.svelte';

  let { children }: { children: Snippet } = $props();
</script>

<a
  href="#main"
  class="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[70] focus:rounded-md focus:bg-accent focus:px-3 focus:py-1 focus:text-accent-fg"
>
  {t('a11y.skipToContent')}
</a>

<div class="flex h-full w-full overflow-hidden">
  <!-- Collapsing slides the sidebar out (width + transform) rather than popping. -->
  <aside
    use:appear={{ index: 0 }}
    inert={ui.sidebarCollapsed}
    class="sidebar-surface relative h-full shrink-0 overflow-hidden transition-[width] duration-(--dur-base) ease-emphasized"
    style:width={ui.sidebarCollapsed ? '0px' : 'var(--sidebar-width)'}
  >
    <div
      class="absolute inset-y-0 left-0 transition-transform duration-(--dur-base) ease-emphasized"
      style:transform={ui.sidebarCollapsed ? 'translateX(-100%)' : 'translateX(0)'}
    >
      <Sidebar />
    </div>
  </aside>

  <main
    id="main"
    tabindex="-1"
    aria-label={t('a11y.mainContent')}
    use:appear={{ index: 3 }}
    class="relative flex h-full min-w-0 flex-1 flex-col border-l border-border bg-bg"
  >
    {@render children()}
  </main>
</div>
