<script lang="ts">
  import { onDestroy } from 'svelte';
  import { duration, reduced, scaleFade } from '#lib/motion';
  import { cn } from '#lib/utils/cn';
  import ProgressRing from './ProgressRing.svelte';

  interface Props {
    status: 'loading' | 'ready' | 'error' | 'idle' | 'none';
    /** Colour of the ready dot (and of the ring as it completes). */
    tone?: 'good' | 'accent';
    /** Load progress, 0 to 100, shown on the ring while `status` is `loading`. */
    progress?: number | null;
    /** Accessible name of the ring while loading. */
    label?: string;
    class?: string;
  }

  let { status, progress = null, label, tone = 'good', class: className }: Props = $props();

  // When a load finishes the ring first completes (and turns green), then it is swapped for the
  // status dot with a short scale-fade, so the end of the loop reads as "now ready".
  let finishing = $state(false);
  // A ring that was spinning keeps spinning while it completes, so nothing snaps back to a start angle.
  let spinningRing = $state(false);
  let previous: Props['status'] | undefined;
  let indeterminate = false;
  let lastProgress = 0;
  // How long the arc takes to catch up to 100 %: the further it has to go, the longer, so a model
  // that loads fast speeds the ring up instead of making it jump.
  let fillMs = $state<number | undefined>(undefined);
  let timer: ReturnType<typeof setTimeout> | undefined;

  // `pre`: the state is settled before the DOM is patched, so the ring is never swapped for the
  // dot for one frame (a flash) between "ready" arriving and the finishing phase starting.
  $effect.pre(() => {
    const current = status;
    if (current === 'loading') {
      indeterminate = progress === null;
      lastProgress = progress ?? 0;
    }
    if (previous === 'loading' && current === 'ready') {
      spinningRing = indeterminate;
      const remaining = indeterminate ? 0 : Math.max(0, 100 - lastProgress);
      fillMs = reduced.current
        ? duration.instant
        : Math.round(duration.base + (remaining / 100) * duration.slow * 2);
      finishing = true;
      timer = setTimeout(() => (finishing = false), fillMs + duration.fast);
    } else if (current !== 'ready') {
      finishing = false;
      clearTimeout(timer);
    }
    previous = current;
  });

  onDestroy(() => clearTimeout(timer));

  const dotColor = $derived(
    status === 'ready'
      ? tone === 'accent'
        ? 'bg-accent'
        : 'bg-good'
      : status === 'error'
        ? 'bg-poor'
        : 'bg-wont'
  );
</script>

<span class={cn('relative inline-grid size-3.5 shrink-0 place-items-center', className)}>
  {#if status === 'loading' || finishing}
    <span class="col-start-1 row-start-1" out:scaleFade={{ start: 0.5 }}>
      <ProgressRing
        value={finishing ? 100 : progress}
        spinning={finishing ? spinningRing : undefined}
        fillMs={finishing ? fillMs : undefined}
        tone={finishing ? tone : 'accent'}
        size={14}
        {label}
      />
    </span>
  {:else if status !== 'none'}
    <span
      aria-hidden="true"
      class={cn('col-start-1 row-start-1 size-2 rounded-full', dotColor)}
      in:scaleFade={{ start: 0.3 }}
      out:scaleFade={{ start: 0.3 }}
    ></span>
  {/if}
</span>
