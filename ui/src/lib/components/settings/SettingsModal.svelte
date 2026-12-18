<script lang="ts">
  import type { Component } from 'svelte';
  import {
    Cpu,
    Download,
    Gauge,
    HardDrive,
    Info,
    Palette,
    Plug,
    Plus,
    Accessibility,
    SlidersHorizontal
  } from '@lucide/svelte';
  import { fadeSlide } from '#lib/motion';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { providers } from '#lib/stores/providers.svelte';
  import { settings } from '#lib/stores/settings.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { cn } from '#lib/utils/cn';
  import { Button, Dialog } from '../ui';
  import AboutSection from './sections/AboutSection.svelte';
  import AccessibilitySection from './sections/AccessibilitySection.svelte';
  import AppearanceSection from './sections/AppearanceSection.svelte';
  import DownloadsSection from './sections/DownloadsSection.svelte';
  import EngineSection from './sections/EngineSection.svelte';
  import GeneralSection from './sections/GeneralSection.svelte';
  import HardwareSection from './sections/HardwareSection.svelte';
  import ModelsSection from './sections/ModelsSection.svelte';
  import ProvidersSection from './sections/ProvidersSection.svelte';

  const sections: { id: string; icon: typeof Cpu; body: Component }[] = [
    { id: 'general', icon: SlidersHorizontal, body: GeneralSection },
    { id: 'appearance', icon: Palette, body: AppearanceSection },
    { id: 'accessibility', icon: Accessibility, body: AccessibilitySection },
    { id: 'models', icon: HardDrive, body: ModelsSection },
    { id: 'providers', icon: Plug, body: ProvidersSection },
    { id: 'engine', icon: Gauge, body: EngineSection },
    { id: 'downloads', icon: Download, body: DownloadsSection },
    { id: 'hardware', icon: Cpu, body: HardwareSection },
    { id: 'about', icon: Info, body: AboutSection }
  ];

  const activeIndex = $derived(
    Math.max(
      0,
      sections.findIndex((s) => s.id === ui.settingsSection)
    )
  );
  const Active = $derived(sections[activeIndex].body);

  // The indicator follows the measured button, so labels that wrap (large text sizes) keep
  // it aligned.
  let buttons = $state<HTMLButtonElement[]>([]);
  let pill = $state({ top: 0, height: 0 });
  $effect(() => {
    void settings.value.accessibility.textSize;
    void ui.settingsOpen;
    const button = buttons[activeIndex];
    if (button) pill = { top: button.offsetTop, height: button.offsetHeight };
  });
</script>

<Dialog
  bind:open={ui.settingsOpen}
  title={t('settings.title')}
  hideTitle
  hideClose
  class="h-[540px] w-[760px]"
>
  <div class="flex h-full min-h-0">
    <nav
      aria-label={t('settings.sectionsLabel')}
      class="relative flex w-[200px] shrink-0 flex-col gap-0.5 border-r border-border bg-surface p-3"
    >
      <h2 class="px-2 pt-1 pb-3 text-sm font-semibold text-fg">{t('settings.title')}</h2>
      <div class="relative flex flex-col gap-0.5">
        <span
          aria-hidden="true"
          class="absolute left-0 w-full rounded-md bg-accent-subtle transition-[top,height] duration-(--dur-base) ease-emphasized"
          style:top="{pill.top}px"
          style:height="{pill.height}px"
        ></span>
        {#each sections as section, i (section.id)}
          {@const Icon = section.icon}
          <button
            bind:this={buttons[i]}
            type="button"
            aria-current={i === activeIndex ? 'page' : undefined}
            onclick={() => ui.setSettingsSection(section.id)}
            class={cn(
              'relative flex min-h-(--control-h) items-center gap-2 rounded-md px-2 py-1 text-left text-sm',
              'transition-colors duration-(--dur-fast) ease-standard',
              i === activeIndex ? 'font-medium text-fg' : 'text-fg-secondary hover:text-fg'
            )}
          >
            <Icon
              class={cn('size-4', i === activeIndex && 'text-accent-text')}
              aria-hidden="true"
            />
            {t(`settings.sections.${section.id}` as MessageKey)}
          </button>
        {/each}
      </div>
    </nav>

    <div class="grid min-w-0 flex-1 overflow-y-auto">
      {#key ui.settingsSection}
        <section
          in:fadeSlide={{ y: 6 }}
          out:fadeSlide={{ y: 0, duration: 100 }}
          class="col-start-1 row-start-1 p-6"
        >
          <!-- The section's primary action sits at the top right, level with its title. -->
          <div class="mb-3 flex min-h-(--control-h) items-center justify-between gap-3">
            <h2 class="text-lg font-semibold text-fg">
              {t(`settings.sections.${sections[activeIndex].id}` as MessageKey)}
            </h2>
            {#if sections[activeIndex].id === 'providers'}
              <Button variant="primary" size="sm" onclick={() => providers.openAdd()}>
                <Plus class="size-3.5" aria-hidden="true" />
                {t('settings.providers.add')}
              </Button>
            {/if}
          </div>
          <Active />
        </section>
      {/key}
    </div>
  </div>
</Dialog>
