<script lang="ts">
  import { Paperclip } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { scaleFade } from '#lib/motion';
  import { hasDraggedFiles } from '#lib/utils/fileDrag';

  let { enabled, onfiles }: { enabled: boolean; onfiles: (files: File[]) => void } = $props();

  let active = $state(false);
  let leaveFrame: number | undefined;

  function reset() {
    if (leaveFrame !== undefined) cancelAnimationFrame(leaveFrame);
    leaveFrame = undefined;
    active = false;
  }

  $effect(() => {
    if (!enabled) reset();
    return reset;
  });

  function show(event: DragEvent) {
    if (!enabled || !hasDraggedFiles(event)) return;
    if (leaveFrame !== undefined) cancelAnimationFrame(leaveFrame);
    leaveFrame = undefined;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy';
    active = true;
  }

  function leave(event: DragEvent) {
    if (!active || event.relatedTarget || leaveFrame !== undefined) return;
    // Some webviews report a null relatedTarget during transitions between children.
    leaveFrame = requestAnimationFrame(reset);
  }

  function drop(event: DragEvent) {
    reset();
    if (!enabled || !hasDraggedFiles(event)) return;
    event.preventDefault();
    const files = Array.from(event.dataTransfer?.files ?? []);
    if (files.length) onfiles(files);
  }
</script>

<svelte:window
  ondragenter={show}
  ondragover={show}
  ondragleave={leave}
  ondragend={reset}
  ondrop={drop}
/>

{#if enabled && active}
  <div
    aria-hidden="true"
    transition:scaleFade
    class="pointer-events-none absolute inset-3 z-20 grid place-items-center rounded-lg border border-dashed border-accent bg-bg/95 p-4 text-center text-fg"
  >
    <div class="grid justify-items-center gap-2">
      <Paperclip class="size-6 text-accent" />
      <p class="text-lg font-semibold">{t('chat.dropFiles')}</p>
    </div>
  </div>
{/if}
