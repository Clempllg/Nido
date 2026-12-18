<script lang="ts">
  import { onDestroy } from 'svelte';
  import { parseAnswer, type Block } from '#lib/markdown/chat';
  import { externalLinks } from '#lib/markdown/render';
  import { streamTextWords } from '#lib/motion';
  import { inView } from '#lib/utils/inView';
  import CodeBlock from './CodeBlock.svelte';

  interface Props {
    source: string;
    /**
     * Parse and sanitize only once the answer is near the viewport. Long chats keep hundreds of
     * stored answers; rendering them all up front would block the first paint. Streaming
     * answers are never lazy.
     */
    lazy?: boolean;
    /** The answer is still arriving: new words resolve in with the streaming-text animation. */
    streaming?: boolean;
  }

  let { source, lazy = false, streaming = false }: Props = $props();

  let latest = '';
  let blocks = $state<Block[]>([]);
  let frame = 0;
  let first = true;
  // Once the content has been near the viewport it stays rendered.
  let seen = $state(false);
  const ready = $derived(!lazy || seen);

  // Re-render at most once per animation frame while the answer streams in (SPEC 6.5). The
  // first render is immediate so stored answers do not flash empty.
  $effect(() => {
    latest = source;
    if (!ready) return;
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

{#if ready}
  <div
    class="nido-markdown"
    use:externalLinks
    use:streamTextWords={{ active: streaming, revision: blocks }}
  >
    {#each blocks as block, i (i)}
      {#if block.kind === 'code'}
        <CodeBlock lang={block.lang} code={block.code} />
      {:else}
        <!-- eslint-disable-next-line svelte/no-at-html-tags -- sanitized by DOMPurify in parseAnswer -->
        {@html block.html}
      {/if}
    {/each}
  </div>
{:else}
  <!-- Placeholder until near the viewport; the plain text stays readable by assistive tech. -->
  <div use:inView={{ onEnter: () => (seen = true), rootMargin: '1200px' }} class="min-h-8">
    <p class="sr-only">{source}</p>
  </div>
{/if}
