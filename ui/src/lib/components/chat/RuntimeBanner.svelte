<script lang="ts">
  import { TriangleAlert } from '@lucide/svelte';
  import { errorMessage } from '#lib/i18n/errors';
  import { t } from '#lib/i18n/t';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { Button } from '../ui';

  interface Props {
    /** Display name of the chat's model. */
    modelName: string;
    modelId: string;
  }

  let { modelName, modelId }: Props = $props();

  let showDetails = $state(false);
  const failure = $derived(runtime.state.kind === 'error' ? runtime.state : null);
</script>

<!-- Shown when the model of this chat crashed or failed to load (SPEC 6.12). -->
{#if failure}
  <div
    role="alert"
    class="mx-auto mt-3 flex w-full max-w-[760px] flex-col gap-2 rounded-lg border border-border bg-surface px-4 py-3"
  >
    <div class="flex items-start gap-3">
      <TriangleAlert class="mt-0.5 size-4 shrink-0 text-poor-text" aria-hidden="true" />
      <div class="min-w-0 flex-1">
        <p class="text-sm font-medium text-fg">{t('chat.crash.title', { model: modelName })}</p>
        <p class="text-sm text-fg-secondary">{errorMessage(failure.error)}</p>
      </div>
      <Button size="sm" variant="primary" onclick={() => runtime.load(modelId)}>
        {t('chat.crash.reload', { model: modelName })}
      </Button>
    </div>
    {#if failure.error.details}
      <button
        type="button"
        aria-expanded={showDetails}
        onclick={() => (showDetails = !showDetails)}
        class="w-fit text-xs text-fg-secondary underline-offset-2 hover:text-fg hover:underline"
      >
        {t('chat.crash.details')}
      </button>
      {#if showDetails}
        <pre
          data-selectable
          class="max-h-40 overflow-auto rounded-md bg-bg p-2 text-xs whitespace-pre-wrap text-fg-secondary">{failure
            .error.details}</pre>
      {/if}
    {/if}
  </div>
{/if}
