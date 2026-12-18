<script lang="ts">
  import { Search, X } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { search } from '#lib/stores/search.svelte';
  import { cn } from '#lib/utils/cn';
  import { formatShortcut, shortcuts } from '#lib/utils/keyboard';
  import { IconButton, Kbd } from '../ui';

  let input = $state<HTMLInputElement>();

  // Cmd+F (or the button) asks for focus; the field exists only while the search is open.
  $effect(() => {
    void search.focusRequest;
    if (search.open) queueMicrotask(() => input?.focus());
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      search.close();
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (event.shiftKey) search.previous();
      else search.next();
    } else if (event.key === 'ArrowDown') {
      // Move into the results list.
      const first = document.querySelector<HTMLElement>('[data-search-result]');
      if (first) {
        event.preventDefault();
        first.focus();
      }
    }
  }
</script>

{#if search.open}
  <div
    role="search"
    class={cn(
      'flex items-center gap-2 rounded-md border border-border bg-bg px-2',
      'focus-within:border-border-strong'
    )}
  >
    <Search class="size-4 shrink-0 text-fg-secondary" aria-hidden="true" />
    <input
      bind:this={input}
      type="search"
      value={search.query}
      oninput={(e) => search.setQuery(e.currentTarget.value)}
      {onkeydown}
      placeholder={t('sidebar.search.placeholder')}
      aria-label={t('sidebar.search.label')}
      class="h-(--control-h) min-w-0 flex-1 bg-transparent text-sm text-fg outline-none placeholder:text-fg-secondary [&::-webkit-search-cancel-button]:hidden nido-bare-focus"
    />
    <IconButton label={t('sidebar.search.close')} size="sm" onclick={() => search.close()}>
      <X class="size-3.5" aria-hidden="true" />
    </IconButton>
  </div>
{:else}
  <button
    type="button"
    onclick={() => search.show()}
    class="flex w-full items-center gap-2 rounded-md px-2 py-(--row-py) text-sm text-fg-secondary transition-colors duration-(--dur-fast) ease-standard hover:bg-surface hover:text-fg"
  >
    <Search class="size-4 shrink-0" aria-hidden="true" />
    <span class="flex-1 text-left">{t('sidebar.search.open')}</span>
    <Kbd>{formatShortcut(shortcuts.find[0])}</Kbd>
  </button>
{/if}
