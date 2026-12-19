<script lang="ts">
  import { Check } from '@lucide/svelte';
  import type { Quant, QuantVariant, VariantEstimate } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { cn } from '#lib/utils/cn';
  import { formatApprox, formatBytes, formatSpeed } from '#lib/utils/format';
  import { quantQuality, speedFeel } from '#lib/utils/quant';
  import { Badge, Button, Skeleton } from '../ui';
  import RatingBadge from './RatingBadge.svelte';

  interface Props {
    variants: QuantVariant[];
    estimates: VariantEstimate[];
    selected: Quant | null;
    /** True while the estimates are being recomputed (the old numbers stay, dimmed). */
    busy?: boolean;
    /** Quants of this repository already on the Mac. */
    installed?: Quant[];
    onselect: (quant: Quant) => void;
  }

  let { variants, estimates, selected, busy = false, installed = [], onselect }: Props = $props();

  const rows = $derived(
    variants.map((variant) => ({
      variant,
      estimate: estimates.find((e) => e.quant === variant.quant)
    }))
  );
</script>

<div class="overflow-x-auto">
  <table
    aria-label={t('marketplace.detail.variantTable')}
    aria-busy={busy}
    class={cn(
      'w-full border-collapse text-sm transition-opacity duration-(--dur-fast) ease-standard',
      busy && 'opacity-60'
    )}
  >
    <thead>
      <tr class="text-left text-xs text-fg-secondary">
        <th scope="col" class="px-1 py-1.5 font-medium">{t('marketplace.detail.columns.quant')}</th>
        <th scope="col" class="px-1 py-1.5 text-right font-medium">
          {t('marketplace.detail.columns.size')}
        </th>
        <th scope="col" class="px-1 py-1.5 text-right font-medium">
          {t('marketplace.detail.columns.memory')}
        </th>
        <th scope="col" class="px-1 py-1.5 text-right font-medium">
          {t('marketplace.detail.columns.speed')}
        </th>
        <th scope="col" class="px-1 py-1.5 font-medium">
          {t('marketplace.detail.columns.rating')}
        </th>
        <th scope="col" class="px-1 py-1.5 text-right font-medium">
          {t('marketplace.detail.columns.action')}
        </th>
      </tr>
    </thead>
    <tbody>
      {#each rows as { variant, estimate } (variant.quant)}
        {@const isSelected = variant.quant === selected}
        {@const quality = quantQuality(variant.quant)}
        <!-- Row clicks are a mouse convenience; the Select button in the row is the keyboard path. -->
        <tr
          aria-current={isSelected ? 'true' : undefined}
          onclick={() => onselect(variant.quant)}
          class={cn(
            'cursor-pointer border-t border-border transition-colors duration-(--dur-fast) ease-standard',
            isSelected ? 'bg-accent-subtle/60' : 'hover:bg-surface'
          )}
        >
          <th scope="row" class="px-1 py-2 text-left font-medium whitespace-nowrap text-fg">
            {#if quality}
              {t(`quant.quality.${quality}`)}
            {/if}
            <div class="flex items-center gap-0.5">
              <span class={quality ? 'font-mono text-xs font-normal text-fg-secondary' : undefined}>
                {variant.quant}
              </span>
              {#if estimate?.recommended}
                <Badge tone="accent" size="sm">{t('marketplace.detail.recommended')}</Badge>
              {/if}
              {#if installed.includes(variant.quant)}
                <Badge tone="good" size="sm">{t('marketplace.detail.installed')}</Badge>
              {/if}
            </div>
          </th>
          <td
            class={cn(
              'px-1 py-2 text-right whitespace-nowrap tabular-nums',
              isSelected ? 'text-fg' : 'text-fg-secondary'
            )}
          >
            {formatBytes(variant.totalSize)}
            {#if variant.files.length === 1 && variant.files[0].size >= 50_000_000_000}
              <div class="text-xs text-fg-secondary">
                {t('marketplace.detail.largeFileWarning')}
              </div>
            {/if}
          </td>
          <td
            class={cn(
              'px-1 py-2 text-right whitespace-nowrap tabular-nums',
              isSelected ? 'text-fg' : 'text-fg-secondary'
            )}
          >
            {#if estimate}
              {formatApprox(
                formatBytes(estimate.estimate.totalBytes),
                estimate.estimate.isApproximate
              )}
            {:else}
              <Skeleton class="h-4 w-14" />
            {/if}
          </td>
          <td
            class={cn(
              'px-1 py-2 text-right whitespace-nowrap tabular-nums',
              isSelected ? 'text-fg' : 'text-fg-secondary'
            )}
            title={estimate?.estimate.isApproximate ? t('rating.estimateHint') : undefined}
          >
            {#if estimate}
              {@const feel = speedFeel(estimate.estimate.tokensPerSecond)}
              {feel ? t(`quant.speed.${feel}`) : t('marketplace.detail.speedUnknown')}
              {#if feel}
                <span class="block text-xs text-fg-secondary">
                  {formatSpeed(estimate.estimate.tokensPerSecond, estimate.estimate.isApproximate)}
                </span>
              {/if}
            {:else}
              <Skeleton class="h-4 w-12" />
            {/if}
          </td>
          <td class="px-1 py-2">
            {#if estimate}
              <RatingBadge
                rating={estimate.estimate.rating}
                approximate={estimate.estimate.isApproximate}
              />
            {:else}
              <Skeleton class="h-5 w-16" />
            {/if}
          </td>
          <td class="px-1 py-2 text-right">
            <Button
              size="sm"
              variant="ghost"
              class="aria-pressed:text-accent-text"
              aria-pressed={isSelected}
              aria-label={isSelected
                ? t('marketplace.detail.selectedQuant', { quant: variant.quant })
                : t('marketplace.detail.select', { quant: variant.quant })}
              onclick={(e: MouseEvent) => {
                e.stopPropagation();
                onselect(variant.quant);
              }}
            >
              {#if isSelected}<Check class="size-3.5" aria-hidden="true" />{/if}
              {isSelected ? t('marketplace.detail.selected') : t('marketplace.detail.selectShort')}
            </Button>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>
