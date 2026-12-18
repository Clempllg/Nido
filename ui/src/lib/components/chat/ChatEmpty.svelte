<script lang="ts">
  import { MessageSquareText } from '@lucide/svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { t } from '#lib/i18n/t';
  import { ui } from '#lib/stores/ui.svelte';
  import { PageHeader } from '../layout';
  import { Button, EmptyState } from '../ui';

  interface Props {
    title?: string;
    greeting?: string;
  }

  let { title, greeting }: Props = $props();
</script>

<PageHeader {title} />
<div class="flex min-h-0 flex-1 flex-col items-center justify-center overflow-y-auto">
  <EmptyState title={greeting ?? t('chat.greeting')} description={t('chat.noModels.description')}>
    {#snippet icon()}<MessageSquareText class="size-6" aria-hidden="true" />{/snippet}
    {#snippet action()}
      <Button variant="primary" onclick={() => goto(resolve('/marketplace/recommended'))}>
        {t('chat.noModels.cta')}
      </Button>
      <Button class="ml-2" onclick={() => ui.openSettings('providers')}>
        {t('chat.noModels.connect')}
      </Button>
    {/snippet}
  </EmptyState>
</div>
<div class="shrink-0 px-6 pb-6">
  <div
    class="mx-auto flex max-w-[760px] items-center rounded-xl border border-border bg-surface px-4 py-3 text-sm text-fg-secondary"
    aria-disabled="true"
  >
    {t('chat.composer.disabledReason')}
  </div>
</div>
