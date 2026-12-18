<script lang="ts">
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { Download } from '@lucide/svelte';
  import { fadeSlide } from '#lib/motion';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { PageHeader } from '#lib/components/layout';
  import { IconButton } from '#lib/components/ui';
  import { ModelDetailPanel } from '#lib/components/marketplace';

  let { children } = $props();

  const tabs = ['recommended', 'explore', 'installed'] as const;
  const active = $derived(tabs.findIndex((tab) => page.url.pathname.endsWith(`/${tab}`)));

  let links = $state<HTMLAnchorElement[]>([]);
  let indicator = $state({ left: 0, width: 0 });

  $effect(() => {
    const link = links[Math.max(active, 0)];
    if (link) indicator = { left: link.offsetLeft, width: link.offsetWidth };
  });
</script>

<PageHeader title={t('marketplace.title')}>
  <IconButton label={t('marketplace.downloads')} disabled>
    <Download class="size-4" aria-hidden="true" />
  </IconButton>
</PageHeader>

<nav
  aria-label={t('marketplace.tabs.label')}
  class="relative flex shrink-0 gap-1 border-b border-border px-4"
>
  {#each tabs as tab, i (tab)}
    <a
      bind:this={links[i]}
      href={resolve(`/marketplace/${tab}` as '/')}
      aria-current={i === active ? 'page' : undefined}
      class="px-3 py-2 text-sm transition-colors duration-(--dur-fast) ease-standard {i === active
        ? 'font-medium text-fg'
        : 'text-fg-secondary hover:text-fg'}"
    >
      {t(`marketplace.tabs.${tab}` as MessageKey)}
    </a>
  {/each}
  <span
    aria-hidden="true"
    class="absolute bottom-0 h-0.5 rounded-full bg-accent transition-[left,width] duration-(--dur-base) ease-emphasized"
    style:left="{indicator.left}px"
    style:width="{indicator.width}px"
  ></span>
</nav>

<div class="grid min-h-0 flex-1 overflow-y-auto">
  {#key page.url.pathname}
    <div
      in:fadeSlide={{ y: 0 }}
      out:fadeSlide={{ y: 0, duration: 100 }}
      class="col-start-1 row-start-1"
    >
      {@render children()}
    </div>
  {/key}
</div>

<ModelDetailPanel />
