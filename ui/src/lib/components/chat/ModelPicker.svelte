<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { Check, ChevronDown, Power, Search, Store } from '@lucide/svelte';
  import { estimateInstalledModels, type Estimate, type InstalledModel } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { cn } from '#lib/utils/cn';
  import { formatSpeed } from '#lib/utils/format';
  import { formatShortcut, shortcuts } from '#lib/utils/keyboard';
  import RatingBadge from '../marketplace/RatingBadge.svelte';
  import { ConfirmDialog, Kbd, Popover, ProgressRing, Switch } from '../ui';

  interface Props {
    /** The model of the open chat. */
    modelId: string | null;
    onselect: (modelId: string) => void;
  }

  let { modelId, onselect }: Props = $props();

  const RECENT_COUNT = 3;

  type Entry =
    | { kind: 'section'; label: string }
    | { kind: 'repo'; label: string }
    | { kind: 'model'; model: InstalledModel; nested: boolean };

  let query = $state('');
  let active = $state(0);
  let estimates = $state<Record<string, Estimate>>({});
  let estimateFailed = $state(false);
  let pending = $state<InstalledModel | null>(null);
  let input = $state<HTMLInputElement>();

  const usable = $derived(models.items.filter((m) => m.available));
  const matching = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return usable;
    return usable.filter((m) =>
      `${m.displayName} ${m.repoId} ${m.quant}`.toLowerCase().includes(q)
    );
  });
  const entries = $derived.by<Entry[]>(() => {
    const out: Entry[] = [];
    const recent = query.trim()
      ? []
      : matching
          .filter((m) => m.lastUsedAt !== null)
          .sort((a, b) => (b.lastUsedAt ?? 0) - (a.lastUsedAt ?? 0))
          .slice(0, RECENT_COUNT);
    if (recent.length > 0) {
      out.push({ kind: 'section', label: t('picker.recent') });
      for (const model of recent) out.push({ kind: 'model', model, nested: false });
    }
    const recentIds = new Set(recent.map((m) => m.id));
    const rest = matching.filter((m) => !recentIds.has(m.id));
    if (rest.length > 0) {
      out.push({ kind: 'section', label: t('picker.installed') });
      // Several quantizations of one repository are grouped under its name.
      const byRepo = new SvelteMap<string, InstalledModel[]>();
      for (const m of rest) byRepo.set(m.repoId, [...(byRepo.get(m.repoId) ?? []), m]);
      for (const group of byRepo.values()) {
        if (group.length > 1) out.push({ kind: 'repo', label: group[0]!.displayName });
        for (const model of group) out.push({ kind: 'model', model, nested: group.length > 1 });
      }
    }
    return out;
  });
  const selectable = $derived(
    entries.filter((e): e is Extract<Entry, { kind: 'model' }> => e.kind === 'model')
  );
  const current = $derived(models.items.find((m) => m.id === modelId));
  const canThink = $derived(!!current?.supportsThinking);
  const thinkingOn = $derived(chats.options?.options.thinking ?? true);
  const loadingThis = $derived(runtime.isLoading && runtime.activeModel === modelId);

  // Reset and refresh (ratings use the memory available right now) every time it opens.
  $effect(() => {
    if (!ui.modelPickerOpen) return;
    untrack(() => {
      query = '';
      active = 0;
      // One local call (stored metadata, live memory): no network, no per-model requests.
      void models.refresh().then(async () => {
        try {
          const live = await estimateInstalledModels();
          estimates = Object.fromEntries(live.map((e) => [e.modelId, e.estimate]));
          estimateFailed = false;
        } catch {
          estimateFailed = true;
        }
      });
    });
    queueMicrotask(() => input?.focus());
  });

  $effect(() => {
    // Keep the highlighted row valid while filtering.
    if (active >= selectable.length) active = Math.max(0, selectable.length - 1);
  });

  const ratingOf = (m: InstalledModel) => estimates[m.id]?.rating ?? m.rating;

  function choose(model: InstalledModel) {
    if (ratingOf(model) === 'wontFit') {
      pending = model;
      return;
    }
    commit(model);
  }

  function commit(model: InstalledModel) {
    ui.modelPickerOpen = false;
    pending = null;
    onselect(model.id);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      active = Math.min(active + 1, selectable.length - 1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      active = Math.max(active - 1, 0);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      const entry = selectable[active];
      if (entry) choose(entry.model);
    }
  }

  function browse() {
    ui.modelPickerOpen = false;
    void goto(resolve('/marketplace/recommended'));
  }

  function unload() {
    ui.modelPickerOpen = false;
    void runtime.unload();
  }
</script>

<Popover
  bind:open={ui.modelPickerOpen}
  side="top"
  align="start"
  label={t('picker.label')}
  class="w-[22rem] p-0"
>
  {#snippet trigger({ props })}
    <button
      type="button"
      {...props}
      aria-label={current
        ? t('picker.triggerLabel', { model: current.displayName })
        : t('picker.trigger')}
      class="inline-flex h-(--control-h) max-w-64 items-center gap-2 rounded-md px-2 text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-elevated hover:text-fg"
    >
      {#if loadingThis}
        <ProgressRing
          value={runtime.progress}
          size={14}
          label={t('picker.loading', { model: current?.displayName ?? '' })}
        />
      {:else}
        <span
          aria-hidden="true"
          class={cn(
            'size-2 shrink-0 rounded-full',
            runtime.isReady && runtime.activeModel === modelId ? 'bg-good' : 'bg-wont'
          )}
        ></span>
      {/if}
      <span class="min-w-0 truncate">{current?.displayName ?? t('picker.trigger')}</span>
      <ChevronDown class="size-3.5 shrink-0" aria-hidden="true" />
    </button>
  {/snippet}

  <div class="flex flex-col">
    <div class="flex items-center gap-2 border-b border-border px-3 py-2">
      <Search class="size-4 shrink-0 text-fg-secondary" aria-hidden="true" />
      <input
        bind:this={input}
        bind:value={query}
        {onkeydown}
        role="combobox"
        aria-expanded="true"
        aria-controls="model-picker-list"
        aria-activedescendant={selectable[active]
          ? `picker-${selectable[active].model.id}`
          : undefined}
        placeholder={t('picker.search')}
        aria-label={t('picker.search')}
        class="h-(--control-h) min-w-0 flex-1 bg-transparent text-sm text-fg outline-none placeholder:text-fg-secondary"
      />
      <Kbd>{formatShortcut(shortcuts.modelPicker[0])}</Kbd>
    </div>

    <ul
      id="model-picker-list"
      role="listbox"
      aria-label={t('picker.label')}
      class="max-h-72 overflow-y-auto p-1"
    >
      {#each entries as entry, i (entry.kind === 'model' ? entry.model.id : `${entry.kind}-${i}`)}
        {#if entry.kind === 'section'}
          <li
            role="presentation"
            class="px-2 pt-2 pb-1 text-xs font-medium text-fg-secondary uppercase"
          >
            {entry.label}
          </li>
        {:else if entry.kind === 'repo'}
          <li role="presentation" class="px-2 pt-1 text-xs text-fg-secondary">{entry.label}</li>
        {:else}
          {@const model = entry.model}
          {@const rating = ratingOf(model)}
          {@const speed = formatSpeed(estimates[model.id]?.tokensPerSecond ?? null)}
          {@const highlighted = selectable[active]?.model.id === model.id}
          <!-- Keyboard use goes through the search field (arrows, Enter); rows are for pointers. -->
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <li
            id="picker-{model.id}"
            role="option"
            tabindex="-1"
            aria-selected={model.id === modelId}
            class={cn(
              'flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 text-sm text-fg',
              entry.nested && 'pl-5',
              highlighted && 'bg-accent-subtle'
            )}
            onclick={() => choose(model)}
            onpointermove={() => (active = selectable.findIndex((s) => s.model.id === model.id))}
          >
            <span class="flex size-4 shrink-0 items-center justify-center">
              {#if model.id === modelId}<Check
                  class="size-3.5 text-accent-text"
                  aria-hidden="true"
                />{/if}
            </span>
            <span class="min-w-0 flex-1 truncate">{entry.nested ? '' : model.displayName}</span>
            <span class={cn('shrink-0 text-xs', highlighted ? 'text-fg' : 'text-fg-secondary')}>
              {model.quant}
            </span>
            {#if rating === 'wontFit'}
              <span class="shrink-0 text-xs text-wont-text">{t('picker.wontFit')}</span>
            {:else}
              {#if rating}<RatingBadge {rating} />{/if}
              {#if speed}<span
                  class={cn(
                    'shrink-0 text-xs tabular-nums',
                    highlighted ? 'text-fg' : 'text-fg-secondary'
                  )}
                >
                  {speed}
                </span>{/if}
            {/if}
          </li>
        {/if}
      {/each}
      {#if entries.length === 0}
        <li role="presentation" class="px-3 py-6 text-center text-sm text-fg-secondary">
          {usable.length === 0 ? t('picker.noModels') : t('picker.empty')}
        </li>
      {/if}
    </ul>
    {#if estimateFailed}
      <p class="border-t border-border px-3 py-1.5 text-xs text-fg-secondary" role="status">
        {t('picker.estimateFailed')}
      </p>
    {/if}

    {#if canThink}
      <div class="flex items-center gap-3 border-t border-border px-3 py-2">
        <div class="min-w-0 flex-1">
          <p class="text-sm text-fg">{t('picker.thinking')}</p>
          <p class="text-xs text-fg-secondary">{t('picker.thinkingHint')}</p>
        </div>
        <Switch
          checked={thinkingOn}
          label={t('picker.thinking')}
          onCheckedChange={(on) => chats.setOptions({ thinking: on })}
        />
      </div>
    {/if}

    <div class="flex items-center justify-between gap-2 border-t border-border p-1">
      <button
        type="button"
        onclick={browse}
        class="flex h-(--control-h) flex-1 items-center gap-2 rounded-sm px-2 text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
      >
        <Store class="size-4" aria-hidden="true" />
        {t('picker.more')}
      </button>
      {#if runtime.isReady}
        <button
          type="button"
          onclick={unload}
          class="flex h-(--control-h) items-center gap-2 rounded-sm px-2 text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
        >
          <Power class="size-4" aria-hidden="true" />
          {t('picker.unload')}
        </button>
      {/if}
    </div>
  </div>
</Popover>

<ConfirmDialog
  open={pending !== null}
  title={t('picker.confirm.title', { name: pending?.displayName ?? '' })}
  description={t('picker.confirm.description')}
  confirmLabel={t('picker.confirm.confirm')}
  onconfirm={() => pending && commit(pending)}
  oncancel={() => (pending = null)}
/>
