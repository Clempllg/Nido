<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import { FolderOpen, ScanSearch } from '@lucide/svelte';
  import {
    importModels,
    pickModelsDirectory,
    scanImportableModels,
    type AppError,
    type ImportCandidate
  } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { models } from '#lib/stores/models.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatBytes } from '#lib/utils/format';
  import RatingBadge from '../marketplace/RatingBadge.svelte';
  import { Badge, Button } from '../ui';

  let candidates = $state<ImportCandidate[]>([]);
  let skipped = $state(0);
  let scanned = $state(false);
  let scanning = $state(false);
  let importing = $state(false);
  let customDir = $state<string | null>(null);
  const selected = new SvelteSet<string>();

  const importable = $derived(candidates.filter((c) => !c.alreadyImported));
  const allSelected = $derived(importable.length > 0 && selected.size === importable.length);

  async function scan(dir: string | null = customDir) {
    scanning = true;
    try {
      const result = await scanImportableModels(dir);
      candidates = result.candidates;
      skipped = result.skipped;
      scanned = true;
      selected.clear();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    } finally {
      scanning = false;
    }
  }

  async function chooseFolder() {
    try {
      const dir = await pickModelsDirectory();
      if (!dir) return;
      customDir = dir;
      await scan(dir);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  function toggle(key: string, on: boolean) {
    if (on) selected.add(key);
    else selected.delete(key);
  }

  function toggleAll(on: boolean) {
    selected.clear();
    if (on) for (const c of importable) selected.add(c.key);
  }

  async function runImport() {
    importing = true;
    try {
      const result = await importModels([...selected]);
      ui.toast(
        t('settings.providers.import.imported', { count: result.imported.length }),
        'success'
      );
      await models.refresh();
      await scan();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    } finally {
      importing = false;
    }
  }
</script>

<section aria-labelledby="import-title" class="mt-8 flex flex-col gap-3">
  <div>
    <h3 id="import-title" class="text-sm font-semibold text-fg">
      {t('settings.providers.import.title')}
    </h3>
    <p class="mt-0.5 text-xs text-fg-secondary">{t('settings.providers.import.description')}</p>
  </div>

  <div class="flex flex-wrap items-center gap-2">
    <Button disabled={scanning} onclick={() => scan()}>
      <ScanSearch class="size-4" aria-hidden="true" />
      {scanning
        ? t('settings.providers.import.scanning')
        : scanned
          ? t('settings.providers.import.scanAgain')
          : t('settings.providers.import.scan')}
    </Button>
    <Button disabled={scanning} onclick={chooseFolder}>
      <FolderOpen class="size-4" aria-hidden="true" />
      {t('settings.providers.import.chooseFolder')}
    </Button>
    {#if customDir}
      <span class="min-w-0 truncate text-xs text-fg-secondary" title={customDir}>{customDir}</span>
    {/if}
  </div>

  <div role="status" aria-live="polite">
    {#if scanned}
      <p class="text-sm text-fg-secondary">
        {candidates.length === 0
          ? t('settings.providers.import.none')
          : t('settings.providers.import.foundCount', { count: candidates.length })}
        {#if skipped > 0}
          · {t('settings.providers.import.skipped', { count: skipped })}
        {/if}
      </p>
    {/if}
  </div>

  {#if candidates.length > 0}
    <div class="flex flex-col gap-2">
      <label class="flex items-center gap-2 text-sm text-fg">
        <input
          type="checkbox"
          checked={allSelected}
          disabled={importable.length === 0}
          onchange={(e) => toggleAll(e.currentTarget.checked)}
          class="size-4 accent-(--color-accent)"
        />
        {t('settings.providers.import.selectAll')}
      </label>
      <ul aria-label={t('settings.providers.import.list')} class="flex flex-col gap-1.5">
        {#each candidates as c (c.key)}
          <li
            class="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-lg border border-border bg-surface px-3 py-2"
          >
            <input
              type="checkbox"
              id="import-{c.key}"
              aria-label={t('settings.providers.import.select', { name: c.displayName })}
              checked={selected.has(c.key)}
              disabled={c.alreadyImported}
              onchange={(e) => toggle(c.key, e.currentTarget.checked)}
              class="size-4 accent-(--color-accent)"
            />
            <div class="min-w-40 flex-1">
              <p class="truncate text-sm font-medium text-fg" title={c.key}>{c.displayName}</p>
              <p class="truncate text-xs text-fg-secondary">
                {t(`settings.providers.sources.${c.source}` as MessageKey)}
                {#if c.partCount > 1}
                  · {t('settings.providers.import.parts', { count: c.partCount })}
                {/if}
              </p>
            </div>
            <Badge>{c.quant}</Badge>
            {#if c.sizeLabel}<Badge>{c.sizeLabel}</Badge>{/if}
            <span class="w-16 text-right text-sm text-fg tabular-nums">
              {formatBytes(c.totalBytes)}
            </span>
            <span class="flex w-20 justify-start">
              {#if c.rating}<RatingBadge rating={c.rating} />{/if}
            </span>
            {#if c.alreadyImported}
              <Badge tone="accent">{t('settings.providers.import.alreadyImported')}</Badge>
            {/if}
          </li>
        {/each}
      </ul>
      <div class="flex justify-end">
        <Button variant="primary" disabled={selected.size === 0 || importing} onclick={runImport}>
          {importing
            ? t('settings.providers.import.importing')
            : t('settings.providers.import.importSelected', { count: selected.size })}
        </Button>
      </div>
    </div>
  {/if}
</section>
