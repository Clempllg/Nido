<script lang="ts">
  import { ChevronRight } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { fadeSlide } from '#lib/motion';
  import { cn } from '#lib/utils/cn';
  import ThinkingStatus from './ThinkingStatus.svelte';

  interface Props {
    text: string;
    /** True while the model is still thinking. */
    live?: boolean;
    /** Time spent thinking, when known. */
    durationMs?: number;
  }

  let { text, live = false, durationMs }: Props = $props();

  const uid = $props.id();
  let open = $state(false);
  const title = $derived(
    durationMs !== undefined
      ? t('chat.reasoning.done', { seconds: Math.max(1, Math.round(durationMs / 1000)) })
      : t('chat.reasoning.stored')
  );
</script>

<div class="mb-2 text-sm text-fg-secondary">
  <button
    type="button"
    aria-expanded={open}
    aria-controls="reasoning-{uid}"
    onclick={() => (open = !open)}
    class="inline-flex items-center gap-1 rounded-sm py-0.5 transition-colors duration-(--dur-fast) ease-standard hover:text-fg"
  >
    <ChevronRight
      class={cn(
        'size-3.5 transition-transform duration-(--dur-fast) ease-standard',
        open && 'rotate-90'
      )}
      aria-hidden="true"
    />
    {#if live}
      <ThinkingStatus />
    {:else}
      {title}
    {/if}
  </button>
  {#if open}
    <p
      id="reasoning-{uid}"
      aria-label={t('chat.reasoning.region')}
      transition:fadeSlide={{ y: 4 }}
      class="mt-1 border-l-2 border-border pl-3 whitespace-pre-wrap"
    >
      {text}
    </p>
  {/if}
</div>
