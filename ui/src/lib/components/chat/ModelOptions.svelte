<script lang="ts">
  import { ChevronRight, RotateCcw, X } from '@lucide/svelte';
  import {
    estimateVariant,
    type Estimate,
    type FlashAttention,
    type LoadOptions,
    type Preset
  } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { slidePanel } from '#lib/motion';
  import { ui } from '#lib/stores/ui.svelte';
  import { chats, type OptionsScope } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { providers } from '#lib/stores/providers.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { cn } from '#lib/utils/cn';
  import { formatBytes, formatContext } from '#lib/utils/format';
  import RatingBadge from '../marketplace/RatingBadge.svelte';
  import { Button, IconButton, SegmentedControl, Select, Switch } from '../ui';
  import NumberField from './NumberField.svelte';

  interface Props {
    onclose: () => void;
    /** Called when a pointer press lands outside the panel (focus stays where the user clicked). */
    ondismiss?: () => void;
    /** The control that toggles the panel: pressing it must not count as an outside press. */
    trigger?: HTMLElement | null;
  }

  let { onclose, ondismiss, trigger = null }: Props = $props();

  let panel = $state<HTMLElement | null>(null);

  // Non-modal dialog: a press anywhere outside closes it. Dropdown lists opened from inside the
  // panel are portaled out of it, so they are treated as inside.
  $effect(() => {
    if (!ondismiss) return;
    const onPress = (e: PointerEvent) => {
      const target = e.target;
      if (!(target instanceof Node)) return;
      if (panel?.contains(target) || trigger?.contains(target)) return;
      if (target instanceof Element && target.closest('[role="listbox"], [role="menu"]')) return;
      ondismiss();
    };
    document.addEventListener('pointerdown', onPress, true);
    return () => document.removeEventListener('pointerdown', onPress, true);
  });

  const DEFAULT_LOAD: LoadOptions = {
    contextLength: 8192,
    gpuLayers: 'auto',
    flashAttention: 'auto',
    threads: null,
    batchSize: null
  };
  const CONTEXT_STEPS = [4096, 8192, 16384, 32768];

  let scopeChoice = $state<OptionsScope>('chat');
  let advanced = $state(false);
  let estimate = $state<Estimate | null>(null);
  let applying = $state(false);

  const options = $derived(chats.options);
  // The sampling values open on their own for the Custom preset.
  let samplingOpen = $state<boolean | null>(null);
  const showSampling = $derived(samplingOpen ?? options?.preset === 'custom');
  // A chat on an external provider keeps sampling options and the system prompt; how the model
  // is loaded (context, GPU layers...) is the provider's business.
  const external = $derived(!!chats.providerId);
  const scope = $derived<OptionsScope>(external ? 'chat' : scopeChoice);
  const providerName = $derived(providers.find(chats.providerId)?.name ?? '');
  const model = $derived(external ? undefined : models.items.find((m) => m.id === chats.modelId));
  const loaded = $derived(
    runtime.isReady && runtime.activeModel === chats.modelId ? runtime.loadOptions : null
  );
  const baseline = $derived(loaded ?? DEFAULT_LOAD);
  // Starts from what is loaded and follows it when a reload finishes.
  let draft = $derived<LoadOptions>({ ...baseline });
  const contextChoices = $derived.by(() => {
    const max = model?.contextLength ?? null;
    const steps = CONTEXT_STEPS.filter((c) => max === null || c <= max);
    if (max !== null && !steps.includes(max)) steps.push(max);
    if (!steps.includes(draft.contextLength)) steps.push(draft.contextLength);
    return steps.sort((a, b) => a - b);
  });
  const reloadSeconds = $derived(Math.max(2, Math.round((model?.totalBytes ?? 0) / 1.5e9) + 1));
  const dirty = $derived(
    draft.contextLength !== baseline.contextLength ||
      draft.gpuLayers !== baseline.gpuLayers ||
      draft.flashAttention !== baseline.flashAttention ||
      draft.threads !== baseline.threads ||
      draft.batchSize !== baseline.batchSize
  );

  // Live memory estimate for the context length being edited.
  $effect(() => {
    const target = model;
    const ctx = draft.contextLength;
    estimate = null;
    if (!target) return;
    let current = true;
    estimateVariant(target.repoId, target.quant, ctx)
      .then((e) => current && (estimate = e))
      .catch(() => {});
    return () => (current = false);
  });

  const presetOptions = (['precise', 'balanced', 'creative', 'custom'] as const).map((value) => ({
    value,
    label: t(`options.presets.${value}`)
  }));
  const scopeOptions = [
    { value: 'chat', label: t('options.scopeChat') },
    { value: 'model', label: t('options.scopeModel') }
  ];
  const flashOptions = (['auto', 'on', 'off'] as const).map((value) => ({
    value,
    label: t(`options.flash.${value}`)
  }));

  async function apply() {
    const id = chats.modelId;
    if (!id) return;
    applying = true;
    try {
      const next = { ...draft };
      if (scope === 'model') await chats.saveLoadDefaults(id, next);
      await runtime.load(id, next);
    } finally {
      applying = false;
    }
  }

  /** Moves focus to the first control when the panel opens. */
  function focusOnOpen(node: HTMLElement) {
    queueMicrotask(() => node.querySelector<HTMLElement>('button, input, textarea')?.focus());
  }

  async function saveDefault() {
    if (!model) return;
    if (await chats.saveAsModelDefault()) {
      ui.toast(t('options.savedDefault', { model: model.displayName }), 'success');
    }
  }

  function optionalNumber(raw: string): number | null {
    const n = Number(raw);
    return raw.trim() === '' || !Number.isFinite(n) || n <= 0 ? null : Math.round(n);
  }
</script>

<!-- A non-modal dialog: focus moves in on open, Esc closes it, the opener gets focus back. -->
<div
  bind:this={panel}
  role="dialog"
  aria-modal="false"
  aria-label={t('options.title')}
  tabindex="-1"
  use:focusOnOpen
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }}
  transition:slidePanel|global={{ side: 'bottom' }}
  class="absolute inset-x-0 bottom-full mb-2 flex max-h-[60vh] flex-col gap-4 overflow-y-auto rounded-xl border border-border bg-elevated p-4 shadow-lg"
>
  <header class="flex items-center gap-2">
    <h2 class="flex-1 text-base font-semibold text-fg">{t('options.title')}</h2>
    <IconButton label={t('options.reset')} size="sm" onclick={() => chats.resetOptions()}>
      <RotateCcw class="size-3.5" aria-hidden="true" />
    </IconButton>
    <IconButton label={t('options.close')} size="sm" onclick={onclose}>
      <X class="size-4" aria-hidden="true" />
    </IconButton>
  </header>

  <div class="flex flex-wrap items-center justify-between gap-3">
    <SegmentedControl
      label={t('options.preset')}
      options={presetOptions}
      value={options?.preset ?? 'balanced'}
      onValueChange={(v) => chats.setOptions({ preset: v as Preset }, scope)}
    />
    {#if !external}
      <SegmentedControl
        label={t('options.scope')}
        options={scopeOptions}
        value={scope}
        onValueChange={(v) => (scopeChoice = v as OptionsScope)}
      />
    {/if}
  </div>

  {#if options}
    <fieldset class="flex flex-col gap-2">
      <legend class="mb-1 text-xs font-medium text-fg-secondary">
        {t('options.instructions')}
      </legend>
      <textarea
        aria-label={t('options.systemPrompt')}
        placeholder={t('options.systemPromptPlaceholder')}
        rows="2"
        value={options.options.systemPrompt ?? ''}
        onchange={(e) => chats.setOptions({ systemPrompt: e.currentTarget.value }, scope)}
        class="w-full resize-none rounded-md border border-border bg-bg px-3 py-2 text-sm text-fg placeholder:text-fg-secondary"
      ></textarea>
    </fieldset>

    <!-- Presets cover most needs: the raw sampling values stay one click away. -->
    <button
      type="button"
      aria-expanded={showSampling}
      onclick={() => (samplingOpen = !showSampling)}
      class="inline-flex w-fit items-center gap-1 text-xs font-medium text-fg-secondary hover:text-fg"
    >
      <ChevronRight
        class={cn(
          'size-3.5 transition-transform duration-(--dur-fast) ease-standard',
          showSampling && 'rotate-90'
        )}
        aria-hidden="true"
      />
      {t('options.sampling')}
    </button>
    {#if showSampling}
      <fieldset class="flex flex-col gap-2">
        <legend class="sr-only">{t('options.sampling')}</legend>
        <NumberField
          label={t('options.temperature')}
          value={options.options.temperature}
          min={0}
          max={2}
          step={0.05}
          onchange={(v) => chats.setOptions({ temperature: v }, scope)}
        />
        <NumberField
          label={t('options.topP')}
          value={options.options.topP}
          min={0}
          max={1}
          step={0.01}
          onchange={(v) => chats.setOptions({ topP: v }, scope)}
        />
        <NumberField
          label={t('options.topK')}
          value={options.options.topK}
          min={0}
          max={200}
          step={1}
          onchange={(v) => chats.setOptions({ topK: v }, scope)}
        />
        <NumberField
          label={t('options.minP')}
          value={options.options.minP}
          min={0}
          max={1}
          step={0.01}
          onchange={(v) => chats.setOptions({ minP: v }, scope)}
        />
        <NumberField
          label={t('options.repeatPenalty')}
          value={options.options.repeatPenalty}
          min={1}
          max={2}
          step={0.01}
          onchange={(v) => chats.setOptions({ repeatPenalty: v }, scope)}
        />
        <label class="flex items-center gap-3 text-sm text-fg">
          <span class="w-28 shrink-0">{t('options.seed')}</span>
          <input
            type="number"
            step="1"
            min="0"
            value={options.options.seed ?? ''}
            placeholder={t('options.seedPlaceholder')}
            onchange={(e) => {
              const raw = e.currentTarget.valueAsNumber;
              // Empty means random: a negative seed clears the stored one at every level.
              void chats.setOptions(
                { seed: Number.isFinite(raw) ? Math.max(0, Math.round(raw)) : -1 },
                scope
              );
            }}
            class="h-(--control-h-sm) w-32 rounded-md border border-border bg-bg px-2 text-sm text-fg tabular-nums placeholder:text-fg-secondary"
          />
          {#if options.options.seed !== null}
            <Button size="sm" variant="ghost" onclick={() => chats.setOptions({ seed: -1 }, scope)}>
              {t('options.seedClear')}
            </Button>
          {/if}
        </label>
      </fieldset>
    {/if}

    {#if model?.supportsThinking}
      <fieldset class="flex flex-col gap-2">
        <legend class="mb-1 text-xs font-medium text-fg-secondary">
          {t('options.thinking')}
        </legend>
        <div class="flex items-center gap-3 text-sm text-fg">
          <span class="min-w-0 flex-1">{t('options.thinkingHint')}</span>
          <Switch
            label={t('options.thinking')}
            checked={options.options.thinking ?? true}
            onCheckedChange={(on) => chats.setOptions({ thinking: on }, scope)}
          />
        </div>
      </fieldset>
    {/if}

    <fieldset class="flex flex-col gap-2">
      <legend class="mb-1 text-xs font-medium text-fg-secondary">
        {t('options.output')}
      </legend>
      <label class="flex items-center gap-3 text-sm text-fg">
        <span class="w-28 shrink-0">{t('options.maxTokens')}</span>
        <input
          type="number"
          min="0"
          step="1"
          value={options.options.maxTokens ?? 0}
          onchange={(e) => {
            const n = Math.max(0, Math.round(e.currentTarget.valueAsNumber || 0));
            void chats.setOptions({ maxTokens: n }, scope);
          }}
          class="h-(--control-h-sm) w-32 rounded-md border border-border bg-bg px-2 text-sm text-fg tabular-nums"
        />
        <span class="text-xs text-fg-secondary">{t('options.maxTokensHint')}</span>
      </label>
    </fieldset>
  {/if}

  {#if options}
    <p class="text-xs text-fg-secondary">{t('options.instantNote')}</p>
  {/if}

  {#if external}
    <p
      class="rounded-md bg-surface px-3 py-2 text-sm text-fg-secondary"
      data-testid="external-note"
    >
      {t('options.externalNotice', { provider: providerName })}
    </p>
  {:else}
    <div class="flex justify-end">
      <Button size="sm" disabled={!model} onclick={saveDefault}>{t('options.saveDefault')}</Button>
    </div>

    <fieldset class="flex flex-col gap-3">
      <legend class="mb-1 text-xs font-medium text-fg-secondary">
        {t('options.memory')} · {t('options.needsReload')}
      </legend>
      <div class="flex flex-col gap-2">
        <span class="text-sm text-fg">{t('options.contextLength')}</span>
        <SegmentedControl
          label={t('options.contextLength')}
          options={contextChoices.map((c) => ({
            value: String(c),
            label:
              c === model?.contextLength && !CONTEXT_STEPS.includes(c)
                ? t('options.modelMax', { size: formatContext(c) })
                : formatContext(c)
          }))}
          value={String(draft.contextLength)}
          onValueChange={(v) => (draft = { ...draft, contextLength: Number(v) })}
          class="self-start"
        />
        {#if estimate}
          <p
            class="flex items-center gap-2 text-xs text-fg-secondary"
            data-testid="memory-estimate"
          >
            {t('options.estimate', { size: formatBytes(estimate.totalBytes) })}
            <RatingBadge rating={estimate.rating} approximate={estimate.isApproximate} />
          </p>
        {/if}
      </div>

      <button
        type="button"
        aria-expanded={advanced}
        onclick={() => (advanced = !advanced)}
        class="inline-flex w-fit items-center gap-1 text-sm text-fg-secondary hover:text-fg"
      >
        <ChevronRight
          class={cn(
            'size-3.5 transition-transform duration-(--dur-fast) ease-standard',
            advanced && 'rotate-90'
          )}
          aria-hidden="true"
        />
        {t('options.advanced')}
      </button>
      {#if advanced}
        <div class="flex flex-col gap-2">
          <div class="flex items-center gap-3 text-sm text-fg">
            <span class="w-28 shrink-0">{t('options.gpuLayers')}</span>
            <SegmentedControl
              label={t('options.gpuLayers')}
              value={typeof draft.gpuLayers === 'number' ? 'custom' : draft.gpuLayers}
              options={[
                { value: 'auto', label: t('options.gpuAuto') },
                { value: 'all', label: t('options.gpuAll') },
                { value: 'custom', label: t('options.gpuCustom') }
              ]}
              onValueChange={(v) =>
                (draft = {
                  ...draft,
                  gpuLayers: v === 'custom' ? 99 : v === 'all' ? 'all' : 'auto'
                })}
            />
            {#if typeof draft.gpuLayers === 'number'}
              <input
                type="number"
                min="0"
                step="1"
                aria-label={t('options.gpuLayers')}
                value={draft.gpuLayers}
                onchange={(e) =>
                  (draft = {
                    ...draft,
                    gpuLayers: Math.max(0, Math.round(e.currentTarget.valueAsNumber || 0))
                  })}
                class="h-(--control-h-sm) w-24 rounded-md border border-border bg-bg px-2 text-sm text-fg tabular-nums"
              />
            {/if}
          </div>
          <div class="flex items-center gap-3 text-sm text-fg">
            <span class="w-28 shrink-0">{t('options.flashAttention')}</span>
            <Select
              label={t('options.flashAttention')}
              options={flashOptions}
              value={draft.flashAttention}
              onValueChange={(v) => (draft = { ...draft, flashAttention: v as FlashAttention })}
              class="min-w-32"
            />
          </div>
          <label class="flex items-center gap-3 text-sm text-fg">
            <span class="w-28 shrink-0">{t('options.threads')}</span>
            <input
              type="number"
              min="0"
              step="1"
              placeholder={t('options.threadsAuto')}
              value={draft.threads ?? ''}
              onchange={(e) =>
                (draft = { ...draft, threads: optionalNumber(e.currentTarget.value) })}
              class="h-(--control-h-sm) w-32 rounded-md border border-border bg-bg px-2 text-sm text-fg tabular-nums placeholder:text-fg-secondary"
            />
          </label>
          <label class="flex items-center gap-3 text-sm text-fg">
            <span class="w-28 shrink-0">{t('options.batchSize')}</span>
            <input
              type="number"
              min="0"
              step="1"
              placeholder={t('options.batchAuto')}
              value={draft.batchSize ?? ''}
              onchange={(e) =>
                (draft = { ...draft, batchSize: optionalNumber(e.currentTarget.value) })}
              class="h-(--control-h-sm) w-32 rounded-md border border-border bg-bg px-2 text-sm text-fg tabular-nums placeholder:text-fg-secondary"
            />
          </label>
        </div>
      {/if}

      {#if dirty}
        <div class="flex items-center gap-3 rounded-md bg-accent-subtle px-3 py-2" role="status">
          <p class="flex-1 text-sm text-fg">
            {t('options.reloadNotice', { seconds: reloadSeconds })}
          </p>
          <Button variant="primary" size="sm" disabled={applying || !chats.modelId} onclick={apply}>
            {applying ? t('options.applying') : t('options.apply')}
          </Button>
        </div>
      {/if}
    </fieldset>
  {/if}
</div>
