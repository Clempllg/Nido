<script lang="ts">
  import { Pencil, Trash2 } from '@lucide/svelte';
  import type { ProviderConfig } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { appear } from '#lib/motion';
  import { providers } from '#lib/stores/providers.svelte';
  import { Badge, Button, IconButton, Switch } from '../ui';
  import ConnectionStatus from './ConnectionStatus.svelte';
  import ProviderLogo from './ProviderLogo.svelte';

  interface Props {
    provider: ProviderConfig;
    index?: number;
    onremove: (provider: ProviderConfig) => void;
  }

  let { provider, index = 0, onremove }: Props = $props();

  let testing = $state(false);
  const models = $derived(providers.modelsById[provider.id]);

  async function test() {
    testing = true;
    await providers.test(provider.id);
    // The test and the model list share one connection: show the count after a good test.
    if (provider.enabled) void providers.loadModels(provider.id, true);
    testing = false;
  }
</script>

<li
  use:appear={{ index }}
  class="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-lg border border-border bg-surface px-4 py-3"
>
  <ProviderLogo kind={provider.kind} class="size-5 text-fg-secondary" />
  <div class="min-w-40 flex-1">
    <p class="flex items-center gap-2 text-sm font-semibold text-fg">
      <span class="truncate">{provider.name}</span>
      {#if !provider.enabled}<Badge>{t('settings.providers.disabled')}</Badge>{/if}
      {#if !provider.isLoopback}<Badge tone="fair">{t('settings.providers.network')}</Badge>{/if}
    </p>
    <p class="truncate text-xs text-fg-secondary" title={provider.baseUrl}>{provider.baseUrl}</p>
  </div>
  <div class="flex flex-col items-start gap-0.5">
    <ConnectionStatus status={provider.status} />
    {#if models}
      <span class="text-xs text-fg-secondary">
        {t('settings.providers.models', { count: models.length })}
      </span>
    {/if}
  </div>
  <Switch
    checked={provider.enabled}
    label={`${t('settings.providers.form.enabled')} ${provider.name}`}
    onCheckedChange={(on) => providers.update(provider.id, { enabled: on })}
  />
  <div class="flex items-center gap-1">
    <Button
      size="sm"
      disabled={testing}
      aria-label={`${t('settings.providers.form.test')} ${provider.name}`}
      onclick={test}
    >
      {testing ? t('settings.providers.form.testing') : t('settings.providers.form.test')}
    </Button>
    <IconButton
      label={`${t('settings.providers.edit')} ${provider.name}`}
      size="sm"
      onclick={() => providers.openEdit(provider.id)}
    >
      <Pencil class="size-4" aria-hidden="true" />
    </IconButton>
    <IconButton
      label={`${t('settings.providers.remove')} ${provider.name}`}
      size="sm"
      onclick={() => onremove(provider)}
    >
      <Trash2 class="size-4" aria-hidden="true" />
    </IconButton>
  </div>
</li>
