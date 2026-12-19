<script lang="ts">
  import { untrack } from 'svelte';
  import { Check, CircleAlert } from '@lucide/svelte';
  import { testProviderDraft, type ConnectionTest, type ProviderKind } from '#lib/api';
  import { platformText } from '#lib/i18n/platform';
  import { t } from '#lib/i18n/t';
  import { providers } from '#lib/stores/providers.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { isLoopbackUrl, typedHost } from '#lib/utils/providers';
  import { Button, SegmentedControl, Switch } from '../ui';
  import ProviderLogo from './ProviderLogo.svelte';

  interface Props {
    /** Editing an existing provider; `undefined` adds a new one. */
    editId?: string;
  }

  let { editId }: Props = $props();

  const DEFAULT_URL: Record<ProviderKind, string> = {
    ollama: 'http://127.0.0.1:11434',
    'openai-compatible': 'http://127.0.0.1:1234'
  };

  const existing = $derived(providers.find(editId));

  // The form owns a draft: it starts from the provider being edited (or from the defaults) and
  // is not re-seeded when the list refreshes underneath it.
  let kind = $state<ProviderKind>(untrack(() => providers.find(editId)?.kind ?? 'ollama'));
  let name = $state(untrack(() => providers.find(editId)?.name ?? ''));
  let baseUrl = $state(untrack(() => providers.find(editId)?.baseUrl ?? DEFAULT_URL[kind]));
  let apiKey = $state('');
  let clearKey = $state(false);
  let enabled = $state(untrack(() => providers.find(editId)?.enabled ?? true));
  let testing = $state(false);
  let saving = $state(false);
  let result = $state<ConnectionTest | null>(null);
  let testedFor = $state('');

  const kindOptions = (['ollama', 'openai-compatible'] as const).map((value) => ({
    value,
    label: t(`settings.providers.kind.${value}`)
  }));
  const remote = $derived(!isLoopbackUrl(baseUrl));
  const stale = $derived(result !== null && testedFor !== `${kind}|${baseUrl}|${apiKey}`);

  function changeKind(next: string) {
    const was = kind;
    kind = next as ProviderKind;
    // Keep a default address in step with the type; never overwrite one the user typed.
    if (!baseUrl.trim() || baseUrl === DEFAULT_URL[was]) baseUrl = DEFAULT_URL[kind];
    result = null;
  }

  async function test() {
    if (!baseUrl.trim()) {
      ui.toast(t('settings.providers.form.needAddress'), 'error');
      return;
    }
    testing = true;
    result = null;
    try {
      result = await testProviderDraft(kind, baseUrl, apiKey || null, editId ?? null);
      testedFor = `${kind}|${baseUrl}|${apiKey}`;
    } catch (error) {
      const e = error as { message?: string };
      result = {
        status: 'error',
        version: null,
        modelCount: null,
        latencyMs: 0,
        message: e.message ?? null
      };
      testedFor = `${kind}|${baseUrl}|${apiKey}`;
    } finally {
      testing = false;
    }
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    try {
      await persist();
    } finally {
      saving = false;
    }
  }

  async function persist() {
    if (editId) {
      const saved = await providers.update(editId, {
        name: name.trim() || null,
        baseUrl,
        enabled,
        apiKey: apiKey.trim() || null,
        clearApiKey: clearKey && !apiKey.trim()
      });
      if (saved) {
        providers.closeForm();
        void providers.test(saved.id);
      }
    } else {
      const added = await providers.add({
        kind,
        name: name.trim() || null,
        baseUrl,
        apiKey: apiKey.trim() || null,
        enabled
      });
      if (added) {
        ui.toast(t('settings.providers.added', { name: added.name }), 'success');
        providers.closeForm();
        void providers.test(added.id);
      }
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      // Closes the form, not the whole settings dialog.
      event.stopPropagation();
      event.preventDefault();
      providers.closeForm();
    }
  }

  function focusOnMount(node: HTMLElement) {
    queueMicrotask(() => node.focus());
  }

  const inputClass =
    'h-(--control-h) w-full rounded-md border border-border bg-bg px-3 text-sm text-fg placeholder:text-fg-secondary';
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form
  {onkeydown}
  onsubmit={save}
  aria-labelledby="provider-form-title"
  class="mb-5 flex flex-col gap-4 rounded-lg border border-border bg-surface p-4"
  data-testid="provider-form"
>
  <h3 id="provider-form-title" class="flex items-center gap-2 text-sm font-semibold text-fg">
    <ProviderLogo {kind} />
    {editId
      ? t('settings.providers.form.editTitle', { name: existing?.name ?? '' })
      : t('settings.providers.form.addTitle')}
  </h3>

  {#if !editId}
    <div class="flex flex-col gap-1.5">
      <span class="text-sm font-medium text-fg">{t('settings.providers.form.kind')}</span>
      <SegmentedControl
        label={t('settings.providers.form.kind')}
        options={kindOptions}
        value={kind}
        onValueChange={changeKind}
        class="self-start"
      />
      <p class="text-xs text-fg-secondary">{t(`settings.providers.kindHint.${kind}`)}</p>
    </div>
  {/if}

  <label class="flex flex-col gap-1.5 text-sm font-medium text-fg">
    {t('settings.providers.form.baseUrl')}
    <input
      use:focusOnMount
      bind:value={baseUrl}
      oninput={() => (result = null)}
      type="text"
      inputmode="url"
      autocomplete="off"
      spellcheck="false"
      required
      aria-describedby="provider-url-hint"
      class={inputClass}
    />
    <span id="provider-url-hint" class="text-xs font-normal text-fg-secondary">
      {t('settings.providers.form.baseUrlHint')}
    </span>
  </label>

  {#if remote}
    <div
      role="note"
      class="rounded-md border border-fair-edge bg-fair-tint px-3 py-2 text-sm text-fair-text"
      data-testid="privacy-note"
    >
      <p class="font-medium">{t('settings.providers.privacy.title')}</p>
      <p>{t('settings.providers.privacy.body', { host: typedHost(baseUrl) })}</p>
    </div>
  {/if}

  <label class="flex flex-col gap-1.5 text-sm font-medium text-fg">
    {t('settings.providers.form.name')}
    <input
      bind:value={name}
      type="text"
      autocomplete="off"
      maxlength="60"
      placeholder={t(`settings.providers.kind.${kind}`)}
      class={inputClass}
    />
  </label>

  <label class="flex flex-col gap-1.5 text-sm font-medium text-fg">
    {t('settings.providers.form.apiKey')}
    <input
      bind:value={apiKey}
      oninput={() => (result = null)}
      type="password"
      autocomplete="off"
      spellcheck="false"
      aria-describedby="provider-key-hint"
      placeholder={existing?.hasApiKey && !clearKey ? '••••••••' : ''}
      class={inputClass}
    />
    <span id="provider-key-hint" class="text-xs font-normal text-fg-secondary">
      {existing?.hasApiKey && !clearKey
        ? t('settings.providers.form.apiKeyStored')
        : platformText(
            'settings.providers.form.apiKeyHint',
            'settings.providers.form.apiKeyHintMac',
            'settings.providers.form.apiKeyHintWindows'
          )}
    </span>
  </label>
  {#if existing?.hasApiKey}
    <label class="flex items-center gap-2 text-sm text-fg">
      <input type="checkbox" bind:checked={clearKey} class="size-4 accent-(--color-accent)" />
      {t('settings.providers.form.clearKey')}
    </label>
  {/if}

  <div class="flex items-center justify-between gap-3">
    <span class="text-sm font-medium text-fg">{t('settings.providers.form.enabled')}</span>
    <Switch
      checked={enabled}
      label={t('settings.providers.form.enabled')}
      onCheckedChange={(on) => (enabled = on)}
    />
  </div>

  <div class="flex flex-wrap items-center gap-3">
    <Button disabled={testing || !baseUrl.trim()} onclick={test}>
      {testing ? t('settings.providers.form.testing') : t('settings.providers.form.test')}
    </Button>
    <div role="status" aria-live="polite" class="min-w-0 flex-1 text-sm" data-testid="test-result">
      {#if result && !stale}
        {#if result.status === 'connected'}
          <p class="flex items-center gap-1.5 text-good-text">
            <Check class="size-4 shrink-0" aria-hidden="true" />
            {result.version
              ? t('settings.providers.form.testOkVersion', {
                  ms: result.latencyMs,
                  version: result.version
                })
              : t('settings.providers.form.testOk', { ms: result.latencyMs })}
            {t('settings.providers.models', { count: result.modelCount ?? 0 })}
          </p>
        {:else}
          <p class="flex items-start gap-1.5 text-poor-text">
            <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            <span>
              {result.status === 'unauthorized'
                ? t('settings.providers.form.testUnauthorized')
                : result.status === 'error'
                  ? t('settings.providers.form.testUnexpected', {
                      kind: t(`settings.providers.kind.${kind}`)
                    })
                  : t('settings.providers.form.testFailed')}
              {#if result.message}
                <span class="block text-xs text-fg-secondary">{result.message}</span>
              {/if}
            </span>
          </p>
        {/if}
      {/if}
    </div>
  </div>

  <div class="flex justify-end gap-2">
    <Button onclick={() => providers.closeForm()}>{t('settings.providers.form.cancel')}</Button>
    <Button type="submit" variant="primary" disabled={saving || !baseUrl.trim()}>
      {editId ? t('settings.providers.form.save') : t('settings.providers.form.saveAdd')}
    </Button>
  </div>
</form>
