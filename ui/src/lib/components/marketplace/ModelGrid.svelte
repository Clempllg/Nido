<script lang="ts">
  import type { ModelSummary } from '#lib/api';
  import ModelCard from './ModelCard.svelte';
  import type { GridEntry } from './types';

  interface Props {
    entries: GridEntry[];
    label: string;
    onopen: (summary: ModelSummary) => void;
  }

  let { entries, label, onopen }: Props = $props();
</script>

<ul aria-label={label} class="grid grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-4">
  {#each entries as entry, i (entry.summary.repoId)}
    <li class="nido-card flex">
      <ModelCard summary={entry.summary} rating={entry.rating} index={i} {onopen} />
    </li>
  {/each}
</ul>
