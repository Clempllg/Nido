<script lang="ts">
  import type { Snippet } from 'svelte';
  import { PanelLeftOpen } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { ui } from '#lib/stores/ui.svelte';
  import { cn } from '#lib/utils/cn';
  import { isWindowsPlatform } from '#lib/utils/platform';
  import { titleWhenTruncated } from '#lib/utils/truncation';
  import { IconButton } from '../ui';
  import TitlebarDragRegion from './TitlebarDragRegion.svelte';

  interface Props {
    title?: string;
    /** Replaces the plain title (e.g. an inline rename field). */
    titleContent?: Snippet;
    /** Called when the title is double-clicked. */
    ontitledblclick?: () => void;
    children?: Snippet;
  }

  let { title, titleContent, ontitledblclick, children }: Props = $props();
</script>

<!-- When the sidebar is collapsed, leave room for the traffic lights and offer a way back. -->
<TitlebarDragRegion
  class={cn(
    'gap-2 px-4 transition-[padding] duration-(--dur-base) ease-standard',
    ui.sidebarCollapsed && !isWindowsPlatform() && 'pl-24'
  )}
>
  {#if ui.sidebarCollapsed}
    <IconButton label={t('sidebar.expand')} size="sm" onclick={() => ui.toggleSidebar()}>
      <PanelLeftOpen class="size-4" aria-hidden="true" />
    </IconButton>
  {/if}
  {#if titleContent}
    <div class="min-w-0 flex-1">{@render titleContent()}</div>
  {:else if title}
    <h1
      use:titleWhenTruncated
      class="min-w-0 flex-1 truncate text-base font-semibold text-fg"
      data-tauri-drag-region={isWindowsPlatform() ? undefined : ''}
      ondblclick={ontitledblclick}
    >
      {title}
    </h1>
  {:else}
    <div class="flex-1" data-tauri-drag-region={isWindowsPlatform() ? undefined : ''}></div>
  {/if}
  {@render children?.()}
</TitlebarDragRegion>
