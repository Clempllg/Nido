<script lang="ts">
  import { Slider } from '../ui';

  interface Props {
    label: string;
    value: number;
    min: number;
    max: number;
    step: number;
    /** Called when the user finishes an edit (slider release, Enter or blur). */
    onchange: (value: number) => void;
  }

  let { label, value, min, max, step, onchange }: Props = $props();

  // Local copy so dragging is smooth; resynced when the stored value changes.
  let local = $derived(value);

  function commit(next: number) {
    if (!Number.isFinite(next)) return;
    const clamped = Math.min(max, Math.max(min, next));
    local = clamped;
    if (clamped !== value) onchange(clamped);
  }
</script>

<div class="flex items-center gap-3">
  <span class="w-28 shrink-0 text-sm text-fg">{label}</span>
  <Slider bind:value={local} {min} {max} {step} {label} onValueCommit={commit} class="flex-1" />
  <input
    type="number"
    {min}
    {max}
    {step}
    value={local}
    aria-label={label}
    onchange={(e) => commit(e.currentTarget.valueAsNumber)}
    class="h-(--control-h-sm) w-20 rounded-md border border-border bg-bg px-2 text-right text-sm text-fg tabular-nums"
  />
</div>
