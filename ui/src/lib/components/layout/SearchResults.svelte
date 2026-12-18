<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import type { ChatSearchHit } from '#lib/api';
  import { errorMessage } from '#lib/i18n/errors';
  import { t } from '#lib/i18n/t';
  import { search } from '#lib/stores/search.svelte';
  import { Button, Skeleton } from '../ui';

  const query = $derived(search.query.trim());
  const total = $derived(search.results.length);

  async function open(hit: ChatSearchHit) {
    search.pendingMessageId = hit.messageId;
    await goto(resolve(`/chat/${hit.chatId}` as '/'));
  }

  /** Splits a snippet around the query so the match can be emphasized. */
  function parts(text: string): { text: string; match: boolean }[] {
    const at = query ? text.toLowerCase().indexOf(query.toLowerCase()) : -1;
    if (at < 0) return [{ text, match: false }];
    return [
      { text: text.slice(0, at), match: false },
      { text: text.slice(at, at + query.length), match: true },
      { text: text.slice(at + query.length), match: false }
    ];
  }

  function onkeydown(event: KeyboardEvent) {
    const items = [...document.querySelectorAll<HTMLElement>('[data-search-result]')];
    const at = items.indexOf(event.currentTarget as HTMLElement);
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      items[Math.min(at + 1, items.length - 1)]?.focus();
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      if (at <= 0) document.querySelector<HTMLInputElement>('[role="search"] input')?.focus();
      else items[at - 1]?.focus();
    }
  }
</script>

{#snippet hitList(hits: ChatSearchHit[], label: string)}
  {#if hits.length > 0}
    <section class="mt-3 first:mt-1">
      <h3 class="px-2 pb-1 text-xs font-medium text-fg-secondary">{label}</h3>
      <ul class="flex flex-col gap-0.5">
        {#each hits as hit (`${hit.chatId}:${hit.messageId ?? 'title'}`)}
          <li>
            <button
              type="button"
              data-search-result
              {onkeydown}
              onclick={() => open(hit)}
              class="flex w-full flex-col gap-0.5 rounded-md px-2 py-(--row-py) text-left text-sm transition-colors duration-(--dur-fast) ease-standard hover:bg-surface"
            >
              {#if hit.messageId !== null}
                <span class="truncate text-xs text-fg-secondary">
                  {hit.title || t('sidebar.search.untitled')}
                </span>
              {/if}
              <span class="line-clamp-2 text-fg">
                {#each parts(hit.messageId === null ? hit.title || t('sidebar.search.untitled') : hit.snippet) as part, i (i)}
                  {#if part.match}<mark class="rounded-sm bg-accent-subtle text-fg">
                      {part.text}
                    </mark>{:else}{part.text}{/if}
                {/each}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
{/snippet}

<div aria-label={t('sidebar.search.results')} class="min-h-0">
  {#if search.error}
    <div role="alert" class="flex flex-col items-start gap-2 px-2 py-3 text-sm text-fg-secondary">
      <p>{errorMessage(search.error)}</p>
      <Button size="sm" onclick={() => search.run()}>{t('common.retry')}</Button>
    </div>
  {:else if search.busy && total === 0}
    <div class="flex flex-col gap-2 px-2 py-2" aria-busy="true">
      <Skeleton class="h-8 w-full" />
      <Skeleton class="h-8 w-4/5" />
      <span class="sr-only">{t('common.loading')}</span>
    </div>
  {:else if !query}
    <p class="px-2 py-3 text-sm text-fg-secondary">{t('sidebar.search.hint')}</p>
  {:else if total === 0}
    <p class="px-2 py-3 text-sm text-fg-secondary">{t('sidebar.search.empty', { query })}</p>
  {:else}
    <p class="sr-only" role="status">{t('sidebar.search.count', { count: total })}</p>
    {@render hitList(search.titleHits, t('sidebar.search.titles'))}
    {@render hitList(search.messageHits, t('sidebar.search.messages'))}
  {/if}
</div>
