<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { HardDrive } from '@lucide/svelte';
  import type { AppError, InstalledModel } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { t } from '#lib/i18n/t';
  import {
    Button,
    ConfirmDialog,
    EmptyState,
    ProgressBar,
    Select,
    Skeleton
  } from '#lib/components/ui';
  import { DeleteModelDialog, InstalledRow } from '#lib/components/marketplace';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatBytes } from '#lib/utils/format';

  let pending = $state<InstalledModel | null>(null);
  let deleting = $state(false);

  type SortKey = 'lastUsed' | 'size' | 'name';
  let sortBy = $state<SortKey>('lastUsed');
  const sortOptions = (['lastUsed', 'size', 'name'] as const).map((value) => ({
    value,
    label: t(`marketplace.installed.sort.${value}`)
  }));
  const sorted = $derived(
    [...models.items].sort((a, b) =>
      sortBy === 'size'
        ? b.totalBytes - a.totalBytes
        : sortBy === 'name'
          ? a.displayName.localeCompare(b.displayName)
          : (b.lastUsedAt ?? 0) - (a.lastUsedAt ?? 0)
    )
  );

  // Batch delete: ids checked in the list (a loaded model cannot be checked).
  let checked = $state<string[]>([]);
  let confirmingBatch = $state(false);
  const checkedModels = $derived(models.items.filter((m) => checked.includes(m.id)));
  const checkedBytes = $derived(
    checkedModels.filter((m) => m.source === 'nido').reduce((n, m) => n + m.totalBytes, 0)
  );
  function toggle(model: InstalledModel, on: boolean) {
    checked = on ? [...checked, model.id] : checked.filter((id) => id !== model.id);
  }
  async function deleteChecked() {
    deleting = true;
    let done = 0;
    try {
      for (const model of checkedModels) {
        await models.remove(model.id);
        done++;
      }
      ui.toast(t('marketplace.installed.batchDeleted', { count: done }), 'success');
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    } finally {
      deleting = false;
      confirmingBatch = false;
      checked = checked.filter((id) => models.items.some((m) => m.id === id));
    }
  }

  onMount(() => {
    void models.refresh();
  });

  const disk = $derived(models.disk);
  const usedPercent = $derived(
    disk && disk.modelsBytes + disk.freeBytes > 0
      ? (disk.modelsBytes / (disk.modelsBytes + disk.freeBytes)) * 100
      : 0
  );

  async function confirmDelete(model: InstalledModel) {
    deleting = true;
    try {
      await models.remove(model.id);
      ui.toast(
        model.source === 'nido'
          ? t('marketplace.installed.deleted', { name: model.displayName })
          : t('marketplace.installed.removed', { name: model.displayName }),
        'success'
      );
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    } finally {
      deleting = false;
      pending = null;
    }
  }

  /** Starts a chat with the model and loads it (unloading whatever else is loaded). */
  async function chatWith(model: InstalledModel) {
    const id = await chats.create(model.id);
    if (!id) return;
    await goto(resolve(`/chat/${id}` as '/'));
    if (runtime.activeModel !== model.id) void runtime.load(model.id);
  }

  async function reveal(model: InstalledModel) {
    try {
      await models.reveal(model.id);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }
</script>

<div class="mx-auto flex max-w-5xl flex-col gap-4 p-4">
  {#if models.error && !models.loaded}
    <div role="alert" class="flex flex-col items-start gap-3 rounded-lg bg-surface p-4">
      <p class="text-sm font-medium text-fg">{t('marketplace.installed.loadError')}</p>
      <p class="text-sm text-fg-secondary">{errorMessage(models.error)}</p>
      <Button onclick={() => models.refresh()}>{t('common.retry')}</Button>
    </div>
  {:else if !models.loaded}
    <div class="flex flex-col gap-2" aria-busy="true">
      {#each [0, 1, 2] as i (i)}<Skeleton class="h-14 w-full" />{/each}
      <span class="sr-only">{t('common.loading')}</span>
    </div>
  {:else if models.items.length === 0}
    <EmptyState
      title={t('marketplace.empty.installed.title')}
      description={t('marketplace.empty.installed.description')}
    >
      {#snippet icon()}<HardDrive class="size-6" aria-hidden="true" />{/snippet}
      {#snippet action()}
        <Button variant="primary" onclick={() => goto(resolve('/marketplace/recommended'))}>
          {t('marketplace.empty.installed.cta')}
        </Button>
      {/snippet}
    </EmptyState>
  {:else}
    {#if disk}
      <section class="flex flex-col gap-1.5" data-testid="disk-usage">
        <p class="text-sm text-fg">
          {t('marketplace.installed.diskUsage', {
            used: formatBytes(disk.modelsBytes),
            free: formatBytes(disk.freeBytes)
          })}
        </p>
        <ProgressBar value={usedPercent} label={t('marketplace.installed.diskLabel')} />
      </section>
    {/if}
    <div class="flex min-h-(--control-h) flex-wrap items-center gap-2">
      {#if checked.length > 0}
        <span class="text-sm text-fg" aria-live="polite">
          {t('marketplace.installed.selection.count', { count: checked.length })}
        </span>
        <Button size="sm" variant="danger" onclick={() => (confirmingBatch = true)}>
          {t('marketplace.installed.selection.delete')}
        </Button>
        <Button size="sm" variant="ghost" onclick={() => (checked = [])}>
          {t('marketplace.installed.selection.clear')}
        </Button>
      {/if}
      <Select
        class="ml-auto w-40"
        label={t('marketplace.installed.sort.label')}
        options={sortOptions}
        value={sortBy}
        onValueChange={(v) => (sortBy = v as SortKey)}
      />
    </div>
    <ul aria-label={t('marketplace.installed.listLabel')} class="flex flex-col gap-2">
      {#each sorted as model, i (model.id)}
        <InstalledRow
          {model}
          index={i}
          loaded={runtime.activeModel === model.id}
          checked={checked.includes(model.id)}
          oncheck={toggle}
          onchat={chatWith}
          onreveal={reveal}
          ondelete={(m) => (pending = m)}
        />
      {/each}
    </ul>
  {/if}
</div>

<ConfirmDialog
  open={confirmingBatch}
  title={t('marketplace.installed.batchConfirm.title', { count: checkedModels.length })}
  description={t('marketplace.installed.batchConfirm.description', {
    size: formatBytes(checkedBytes)
  })}
  confirmLabel={t('marketplace.installed.batchConfirm.confirm')}
  destructive
  busy={deleting}
  onconfirm={deleteChecked}
  oncancel={() => (confirmingBatch = false)}
/>

<DeleteModelDialog
  model={pending}
  busy={deleting}
  onconfirm={confirmDelete}
  oncancel={() => (pending = null)}
/>
