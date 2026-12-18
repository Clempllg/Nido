<script lang="ts">
  import { onDestroy } from 'svelte';
  import { parseAnswer, type Block } from '#lib/markdown/chat';
  import { externalLinks } from '#lib/markdown/render';
  import CodeBlock from './CodeBlock.svelte';

  interface Props {
    source: string;
  }

  let { source }: Props = $props();

  let latest = '';
  let blocks = $state<Block[]>([]);
  let frame = 0;
  let first = true;

  // Re-render at most once per animation frame while the answer streams in (SPEC 6.5). The
  // first render is immediate so stored answers do not flash empty.
  $effect(() => {
    latest = source;
    if (first) {
      first = false;
      blocks = parseAnswer(source);
      return;
    }
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      blocks = parseAnswer(latest);
    });
  });

  onDestroy(() => {
    if (frame) cancelAnimationFrame(frame);
  });
</script>

<div class="nido-markdown" use:externalLinks>
  {#each blocks as block, i (i)}
    {#if block.kind === 'code'}
      <CodeBlock lang={block.lang} code={block.code} />
    {:else}
      <!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitized by DOMPurify in parseAnswer -->
      {@html block.html}
    {/if}
  {/each}
</div>
