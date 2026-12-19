<script lang="ts">
  import { onMount } from 'svelte';
  import { Download, Sparkles } from '@lucide/svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { t } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';
  import { downloads } from '#lib/stores/downloads.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { recommendations } from '#lib/stores/recommendations.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { formatSpeed, modelName } from '#lib/utils/format';
  import { quantQuality, speedFeel } from '#lib/utils/quant';
  import { DownloadRow } from '../downloads';
  import { PageHeader } from '../layout';
  import { RatingBadge } from '../marketplace';
  import { Button, EmptyState } from '../ui';

  interface Props {
    title?: string;
  }

  let { title }: Props = $props();

  // First run: nothing to chat with yet. Lead with the single best pick for this Mac, so a
  // newcomer can go from launch to a download in one click.
  onMount(() => {
    void recommendations.load();
  });

  const pick = $derived(recommendations.sections[0]?.items[0] ?? null);
  const job = $derived(pick ? downloads.forModel(pick.summary.repoId, pick.quant) : null);
  const installed = $derived(
    pick
      ? (models.items.find((m) => m.repoId === pick.summary.repoId && m.quant === pick.quant) ??
          null)
      : null
  );
  const quality = $derived(pick ? quantQuality(pick.quant) : null);
  const feel = $derived(pick ? speedFeel(pick.estimate.tokensPerSecond) : null);
  let starting = $state(false);

  async function download() {
    if (!pick) return;
    starting = true;
    try {
      await downloads.start(pick.summary.repoId, pick.quant);
    } finally {
      starting = false;
    }
  }

  async function startChat() {
    if (!installed) return;
    const id = await chats.create(installed.id);
    if (id) await goto(resolve(`/chat/${id}` as '/'));
  }
</script>

<PageHeader {title} />
<div class="flex min-h-0 flex-1 flex-col items-center justify-center overflow-y-auto">
  <EmptyState title={t('chat.firstModel.title')} description={t('chat.firstModel.description')}>
    {#snippet action()}
      <div class="flex w-full flex-col items-center gap-4">
        {#if pick}
          <section
            aria-label={t('chat.firstModel.pickLabel')}
            class="flex w-80 flex-col gap-3 rounded-lg border border-border bg-surface p-4 text-left"
          >
            <div class="flex items-start gap-2">
              <Sparkles class="mt-0.5 size-4 shrink-0 text-accent-text" aria-hidden="true" />
              <div class="min-w-0 flex-1">
                <p class="text-xs text-fg-secondary">{t('chat.firstModel.pick')}</p>
                <p class="truncate text-sm font-semibold text-fg" title={pick.summary.repoId}>
                  {modelName(pick.summary.name)}
                </p>
              </div>
              <RatingBadge
                rating={pick.estimate.rating}
                approximate={pick.estimate.isApproximate}
              />
            </div>
            <p class="text-xs text-fg-secondary">
              {quality ? t(`quant.quality.${quality}`) : pick.quant}
              {#if feel}· {t(`quant.speed.${feel}`)}
                ({formatSpeed(pick.estimate.tokensPerSecond, pick.estimate.isApproximate)}){/if}
              · <span class="font-mono">{pick.quant}</span>
            </p>
            {#if installed}
              <Button variant="primary" onclick={startChat}>{t('chat.firstModel.start')}</Button>
            {:else if job && job.state.kind !== 'completed' && job.state.kind !== 'cancelled'}
              <ul class="rounded-md border border-border bg-bg"><DownloadRow {job} /></ul>
            {:else}
              <Button variant="primary" disabled={starting} onclick={download}>
                <Download class="size-4" aria-hidden="true" />
                {t('chat.firstModel.download')}
              </Button>
            {/if}
          </section>
        {/if}
        <div class="flex flex-wrap justify-center gap-2">
          <Button onclick={() => goto(resolve('/marketplace/recommended'))}>
            {t('chat.noModels.cta')}
          </Button>
          <Button variant="ghost" onclick={() => ui.openSettings('providers')}>
            {t('chat.noModels.connect')}
          </Button>
        </div>
      </div>
    {/snippet}
  </EmptyState>
</div>
