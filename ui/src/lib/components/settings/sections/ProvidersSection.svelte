<script lang="ts">
  import { onMount } from 'svelte';
  import { RefreshCw } from '@lucide/svelte';
  import type { DetectedProvider, ProviderConfig } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { providers } from '#lib/stores/providers.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { logoKind } from '#lib/utils/providers';
  import { Button, ConfirmDialog, EmptyState } from '../../ui';
  import ImportModels from '../../providers/ImportModels.svelte';
  import ProviderForm from '../../providers/ProviderForm.svelte';
  import ProviderLogo from '../../providers/ProviderLogo.svelte';
  import ProviderRow from '../../providers/ProviderRow.svelte';

  let removing = $state<ProviderConfig | null>(null);
  // Keep the name while the confirmation animates out.
  let removingName = $state('');
  let adding = $state<string | null>(null);

  onMount(() => {
    void providers.refresh();
    void providers.detect();
    // Statuses are checked when the section opens so the dots are current.
    void (async () => {
      await providers.refresh();
      for (const p of providers.enabled) void providers.loadModels(p.id, true);
    })();
  });

  const form = $derived(providers.form);

  async function addDetected(d: DetectedProvider) {
    adding = d.baseUrl;
    const added = await providers.add({
      kind: d.kind,
      name: d.name,
      baseUrl: d.baseUrl,
      apiKey: null,
      enabled: true
    });
    if (added) {
      ui.toast(t('settings.providers.added', { name: added.name }), 'success');
      await providers.test(added.id);
      void providers.loadModels(added.id, true);
    }
    adding = null;
  }

  async function confirmRemove() {
    const target = removing;
    removing = null;
    if (target && (await providers.remove(target.id))) {
      ui.toast(t('settings.providers.removed', { name: target.name }), 'success');
    }
  }
</script>

<p class="mb-4 text-sm text-fg-secondary">{t('settings.providers.intro')}</p>

{#if form}
  {#key form.mode === 'edit' ? form.id : 'add'}
    <ProviderForm editId={form.mode === 'edit' ? form.id : undefined} />
  {/key}
{/if}

<section aria-labelledby="detected-title" class="mb-6">
  <div class="mb-2 flex items-center justify-between gap-3">
    <div>
      <h3 id="detected-title" class="text-sm font-semibold text-fg">
        {t('settings.providers.detectedTitle')}
      </h3>
      <p class="text-xs text-fg-secondary">{t('settings.providers.detectedHint')}</p>
    </div>
    <Button size="sm" disabled={providers.detecting} onclick={() => providers.detect()}>
      <RefreshCw class="size-3.5" aria-hidden="true" />
      {t('settings.providers.detectAgain')}
    </Button>
  </div>
  <div role="status" aria-live="polite">
    {#if providers.detecting && !providers.detectedOnce}
      <p class="text-sm text-fg-secondary">{t('settings.providers.detecting')}</p>
    {/if}
  </div>
  <ul aria-label={t('settings.providers.detectedTitle')} class="flex flex-col gap-1.5">
    {#each providers.detected as d (d.baseUrl)}
      <li
        class="flex flex-wrap items-center gap-x-4 gap-y-1 rounded-lg border border-border bg-surface px-4 py-2.5"
      >
        <ProviderLogo kind={logoKind(d)} class="size-5 text-fg-secondary" />
        <div class="min-w-40 flex-1">
          <p class="text-sm font-semibold text-fg">{d.name}</p>
          <p class="text-xs text-fg-secondary">{d.baseUrl}</p>
        </div>
        <!-- A detected server that is not running is not an error: say it once, in gray. -->
        {#if d.status === 'connected'}
          <div class="flex flex-col items-start gap-0.5">
            <span class="inline-flex items-center gap-1.5 text-xs text-fg">
              <span class="size-1.5 rounded-full bg-good" aria-hidden="true"></span>
              {t('settings.providers.detectedRunning')}
            </span>
            {#if d.modelCount !== null}
              <span class="text-xs text-fg-secondary">
                {t('settings.providers.models', { count: d.modelCount })}
              </span>
            {/if}
          </div>
        {/if}
        {#if d.alreadyAdded}
          <span class="w-16 text-right text-xs text-fg-secondary">
            {t('settings.providers.detectedAdded')}
          </span>
        {:else if d.status === 'connected'}
          <Button
            size="sm"
            disabled={adding === d.baseUrl}
            aria-label={`${t('settings.providers.detectedAdd')} ${d.name}`}
            onclick={() => addDetected(d)}
          >
            {t('settings.providers.detectedAdd')}
          </Button>
        {:else}
          <span class="inline-flex items-center gap-1.5 text-xs text-fg-secondary">
            <span class="size-1.5 rounded-full bg-wont" aria-hidden="true"></span>
            {t('settings.providers.detectedOffline')}
          </span>
        {/if}
      </li>
    {/each}
  </ul>
  {#if providers.detectedOnce && providers.detected.every((d) => d.status !== 'connected')}
    <p class="mt-2 text-xs text-fg-secondary">{t('settings.providers.detectedNone')}</p>
  {/if}
</section>

<section aria-labelledby="configured-title">
  <h3 id="configured-title" class="mb-2 text-sm font-semibold text-fg">
    {t('settings.providers.configured')}
  </h3>
  {#if providers.error}
    <p role="alert" class="text-sm text-poor-text">{t('settings.providers.loadFailed')}</p>
  {:else if providers.loaded && providers.items.length === 0}
    <EmptyState
      title={t('settings.providers.none')}
      description={t('settings.providers.noneHint')}
      class="py-6"
    />
  {:else}
    <ul aria-label={t('settings.providers.list')} class="flex flex-col gap-2">
      {#each providers.items as provider, i (provider.id)}
        <ProviderRow
          {provider}
          index={i}
          onremove={(p) => {
            removingName = p.name;
            removing = p;
          }}
        />
      {/each}
    </ul>
  {/if}
</section>

<ImportModels />

<ConfirmDialog
  open={removing !== null}
  title={t('settings.providers.removeConfirm.title', { name: removing?.name ?? removingName })}
  description={t('settings.providers.removeConfirm.description')}
  confirmLabel={t('settings.providers.removeConfirm.confirm')}
  destructive
  onconfirm={confirmRemove}
  oncancel={() => (removing = null)}
/>
