<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import {
    Check,
    ChevronsUpDown,
    ChevronDown,
    Plus,
    Power,
    Search,
    Settings2
  } from '@lucide/svelte';
  import {
    estimateInstalledModels,
    type Estimate,
    type InstalledModel,
    type ProviderModel
  } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { providers } from '#lib/stores/providers.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { cn } from '#lib/utils/cn';
  import { formatBytes, formatSpeed } from '#lib/utils/format';
  import { formatShortcut, shortcuts } from '#lib/utils/keyboard';
  import { dotStatus, logoKind, statusKey } from '#lib/utils/providers';
  import RatingBadge from '../marketplace/RatingBadge.svelte';
  import { ProviderLogo } from '../providers';
  import {
    Button,
    ConfirmDialog,
    Kbd,
    Popover,
    RollingText,
    Skeleton,
    StatusDot,
    Switch
  } from '../ui';

  interface Props {
    /** The model of the open chat (an installed model id, or a name on `providerId`). */
    modelId: string | null;
    /** The external provider of the open chat; `null` for Nido's own runtime. */
    providerId?: string | null;
    onselect: (modelId: string) => void;
    onselectProvider?: (providerId: string, modelId: string) => void;
  }

  let { modelId, providerId = null, onselect, onselectProvider }: Props = $props();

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
  let providerMenuOpen = $state(false);
  let providerButton = $state<HTMLButtonElement>();

  // The provider whose models are listed (not necessarily the chat's: picking a model is what
  // changes the chat). `null` is Nido's own runtime.
  const shownId = $derived(providers.pickerId);
  const shown = $derived(providers.find(shownId));
  const external = $derived(shown !== undefined);
  const extState = $derived(shown ? (providers.modelsState[shown.id] ?? 'idle') : 'idle');
  const extError = $derived(shown ? providers.modelsError[shown.id] : undefined);
  const extModels = $derived.by<ProviderModel[]>(() => {
    if (!shown) return [];
    const all = providers.modelsById[shown.id] ?? [];
    const q = query.trim().toLowerCase();
    return q ? all.filter((m) => m.displayName.toLowerCase().includes(q)) : all;
  });
  const chatProvider = $derived(providers.find(providerId));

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
  const selectableCount = $derived(external ? extModels.length : selectable.length);
  const current = $derived(providerId ? undefined : models.items.find((m) => m.id === modelId));
  const currentName = $derived(providerId ? modelId : (current?.displayName ?? null));
  const canThink = $derived(!external && !!current?.supportsThinking);
  const thinkingOn = $derived(chats.options?.options.thinking ?? true);
  const loadingThis = $derived(!providerId && runtime.isLoading && runtime.activeModel === modelId);
  const triggerStatus = $derived(
    providerId
      ? dotStatus(chatProvider?.status ?? 'unknown')
      : loadingThis
        ? 'loading'
        : runtime.isReady && runtime.activeModel === modelId
          ? 'ready'
          : 'idle'
  );
  const listboxLabel = $derived(shown ? shown.name : t('picker.nidoName'));

  // Reset and refresh (ratings use the memory available right now) every time it opens.
  $effect(() => {
    if (!ui.modelPickerOpen) return;
    untrack(() => {
      query = '';
      active = 0;
      providerMenuOpen = false;
      // Start on the chat's own provider (or Nido) and keep the list of providers fresh.
      providers.pickerId = providers.find(providerId)?.enabled ? providerId : null;
      void providers.refresh().then(() => {
        if (providers.pickerId && !providers.find(providers.pickerId)?.enabled)
          providers.pickerId = null;
        if (providers.pickerId) void providers.loadModels(providers.pickerId, true);
      });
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
    if (active >= selectableCount) active = Math.max(0, selectableCount - 1);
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

  const detailsOf = (m: ProviderModel): string[] =>
    [m.parameterSize, m.quantization, m.sizeBytes ? formatBytes(m.sizeBytes) : null].filter(
      (d): d is string => !!d
    );

  function chooseExternal(model: ProviderModel) {
    if (!shown) return;
    ui.modelPickerOpen = false;
    onselectProvider?.(shown.id, model.id);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      active = Math.min(active + 1, selectableCount - 1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      active = Math.max(active - 1, 0);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (external) {
        const model = extModels[active];
        if (model) chooseExternal(model);
      } else {
        const entry = selectable[active];
        if (entry) choose(entry.model);
      }
    }
  }

  function browse() {
    ui.modelPickerOpen = false;
    void goto(resolve('/marketplace/recommended'));
  }

  function switchProvider(id: string | null) {
    providerMenuOpen = false;
    providers.pickerId = id;
    query = '';
    active = 0;
    if (id) void providers.loadModels(id, true);
    queueMicrotask(() => input?.focus());
  }

  function openProviderSettings() {
    ui.modelPickerOpen = false;
    ui.openSettings('providers');
  }

  function menuKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      // Closes the provider list, not the whole picker.
      event.stopPropagation();
      event.preventDefault();
      providerMenuOpen = false;
      providerButton?.focus();
    }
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
      aria-label={currentName
        ? t('picker.triggerLabel', { model: currentName })
        : t('picker.trigger')}
      class="inline-flex h-(--control-h) max-w-64 items-center gap-2 rounded-md px-2 text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-elevated hover:text-fg"
    >
      <StatusDot
        status={triggerStatus}
        progress={runtime.progress}
        label={t('picker.loading', { model: currentName ?? '' })}
      />
      <RollingText text={currentName ?? t('picker.trigger')} />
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
        aria-activedescendant={selectableCount > 0 ? `picker-option-${active}` : undefined}
        placeholder={t('picker.search')}
        aria-label={t('picker.search')}
        class="h-(--control-h) min-w-0 flex-1 bg-transparent text-sm text-fg outline-none placeholder:text-fg-secondary nido-bare-focus"
      />
      <Kbd>{formatShortcut(shortcuts.modelPicker[0])}</Kbd>
    </div>

    <ul
      id="model-picker-list"
      role="listbox"
      aria-label={t('picker.listLabel', { name: listboxLabel })}
      class="max-h-72 overflow-y-auto p-1"
    >
      {#if external}
        {#each extModels as model, i (model.id)}
          {@const highlighted = i === active}
          <!-- Keyboard use goes through the search field (arrows, Enter); rows are for pointers. -->
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <li
            id="picker-option-{i}"
            role="option"
            tabindex="-1"
            aria-selected={providerId === shown?.id && model.id === modelId}
            class={cn(
              'flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 text-sm text-fg',
              highlighted && 'bg-accent-subtle'
            )}
            onclick={() => chooseExternal(model)}
            onpointermove={() => (active = i)}
          >
            <span class="flex size-4 shrink-0 items-center justify-center">
              {#if providerId === shown?.id && model.id === modelId}<Check
                  class="size-3.5 text-accent-text"
                  aria-hidden="true"
                />{/if}
            </span>
            <span class="min-w-0 flex-1 truncate">{model.displayName}</span>
            {#each detailsOf(model) as detail, d (d)}
              <span class={cn('shrink-0 text-xs', highlighted ? 'text-fg' : 'text-fg-secondary')}>
                {detail}
              </span>
            {/each}
          </li>
        {/each}
        {#if extState === 'loading' && extModels.length === 0}
          <li role="presentation" class="flex flex-col gap-2 px-3 py-4" aria-busy="true">
            <Skeleton class="h-5 w-full" />
            <Skeleton class="h-5 w-4/5" />
            <span class="sr-only">{t('picker.providerLoading', { name: shown?.name ?? '' })}</span>
          </li>
        {:else if extState === 'error'}
          <li
            role="presentation"
            class="flex flex-col items-center gap-2 px-4 py-5 text-center"
            data-testid="provider-error"
          >
            <p class="text-sm font-medium text-fg">
              {extError?.code === 'ProviderUnauthorized'
                ? t('picker.providerDenied', { name: shown?.name ?? '' })
                : t('picker.providerOffline', { name: shown?.name ?? '' })}
            </p>
            <p class="text-xs text-fg-secondary">{t('picker.providerOfflineHint')}</p>
            <div class="mt-1 flex gap-2">
              <Button size="sm" onclick={() => shown && providers.loadModels(shown.id, true)}>
                {t('picker.providerRetry')}
              </Button>
              <Button size="sm" variant="ghost" onclick={openProviderSettings}>
                {t('picker.manageProviders')}
              </Button>
            </div>
          </li>
        {:else if extState === 'ready' && extModels.length === 0}
          <li role="presentation" class="px-4 py-6 text-center">
            {#if query.trim()}
              <p class="text-sm text-fg-secondary">{t('picker.providerSearchEmpty')}</p>
            {:else}
              <p class="text-sm font-medium text-fg">
                {t('picker.providerNoModels', { name: shown?.name ?? '' })}
              </p>
              <p class="mt-1 text-xs text-fg-secondary">
                {t('picker.providerNoModelsHint', { name: shown?.name ?? '' })}
              </p>
            {/if}
          </li>
        {/if}
      {:else}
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
            {@const position = selectable.findIndex((s) => s.model.id === model.id)}
            {@const highlighted = position === active}
            <!-- Keyboard use goes through the search field (arrows, Enter); rows are for pointers. -->
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <li
              id="picker-option-{position}"
              role="option"
              tabindex="-1"
              aria-selected={model.id === modelId}
              class={cn(
                'flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 text-sm text-fg',
                entry.nested && 'pl-5',
                highlighted && 'bg-accent-subtle'
              )}
              onclick={() => choose(model)}
              onpointermove={() => (active = position)}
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
          <li role="presentation" class="flex flex-col items-center gap-2 px-4 py-6 text-center">
            {#if usable.length === 0}
              <p class="text-sm font-medium text-fg">{t('picker.noModels')}</p>
              <p class="text-xs text-fg-secondary">{t('picker.noModelsHint')}</p>
              <Button size="sm" class="mt-1" onclick={browse}>{t('picker.more')}</Button>
            {:else}
              <p class="text-sm text-fg-secondary">{t('picker.empty')}</p>
            {/if}
          </li>
        {/if}
      {/if}
    </ul>
    {#if external}
      <p class="border-t border-border px-3 py-1.5 text-xs text-fg-secondary">
        {t('picker.managed', { name: shown?.name ?? '' })}
      </p>
    {/if}
    {#if estimateFailed && !external}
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

    {#if providerMenuOpen}
      <ul
        role="menu"
        aria-label={t('picker.providerMenu')}
        tabindex="-1"
        onkeydown={menuKeydown}
        class="flex flex-col gap-0.5 border-t border-border p-1"
      >
        {#each [null, ...providers.enabled] as provider (provider?.id ?? 'nido')}
          {@const selected = (provider?.id ?? null) === shownId}
          <li role="presentation">
            <button
              type="button"
              role="menuitemradio"
              aria-checked={selected}
              onclick={() => switchProvider(provider?.id ?? null)}
              class={cn(
                'flex h-(--control-h) w-full items-center gap-2 rounded-sm px-2 text-sm text-fg transition-colors duration-(--dur-fast) ease-standard hover:bg-surface',
                selected && 'bg-accent-subtle'
              )}
            >
              <ProviderLogo kind={logoKind(provider)} />
              <span class="min-w-0 flex-1 truncate text-left">
                {provider?.name ?? t('picker.nidoName')}
              </span>
              <span
                class="inline-flex"
                title={provider
                  ? t(statusKey(provider.status))
                  : runtime.isReady
                    ? t('picker.nidoReady')
                    : t('picker.nidoIdle')}
              >
                <StatusDot
                  status={provider
                    ? dotStatus(provider.status)
                    : runtime.isReady
                      ? 'ready'
                      : 'idle'}
                />
              </span>
              <span class="sr-only">
                {provider
                  ? t(statusKey(provider.status))
                  : runtime.isReady
                    ? t('picker.nidoReady')
                    : t('picker.nidoIdle')}
              </span>
              {#if selected}<Check class="size-3.5 text-accent-text" aria-hidden="true" />{/if}
            </button>
          </li>
        {/each}
        <li role="presentation">
          <button
            type="button"
            role="menuitem"
            onclick={openProviderSettings}
            class="flex h-(--control-h) w-full items-center gap-2 rounded-sm px-2 text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
          >
            {#if providers.items.length === 0}
              <Plus class="size-4" aria-hidden="true" />
              {t('picker.addProvider')}
            {:else}
              <Settings2 class="size-4" aria-hidden="true" />
              {t('picker.manageProviders')}
            {/if}
          </button>
        </li>
      </ul>
    {/if}

    <div class="flex items-center justify-between gap-2 border-t border-border p-1">
      <button
        bind:this={providerButton}
        type="button"
        aria-haspopup="menu"
        aria-expanded={providerMenuOpen}
        aria-label={t('picker.switchLabel', { name: shown?.name ?? t('picker.nidoName') })}
        onclick={() => (providerMenuOpen = !providerMenuOpen)}
        class="flex h-(--control-h) min-w-0 flex-1 items-center gap-2 rounded-sm px-2 text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
      >
        <ProviderLogo kind={logoKind(shown)} />
        <span class="min-w-0 truncate">{shown?.name ?? t('picker.nidoName')}</span>
        <ChevronsUpDown class="ml-auto size-3.5 shrink-0" aria-hidden="true" />
      </button>
      {#if !external && runtime.isReady}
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
