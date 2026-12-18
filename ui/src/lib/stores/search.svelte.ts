import { searchChats, type AppError, type ChatSearchHit } from '#lib/api';
import { chats } from './chats.svelte';

export const SEARCH_DEBOUNCE_MS = 200;

/** A match in the open chat, in conversation order. */
export interface ChatMatch {
  messageId: string;
}

/**
 * Chat search (SPEC 6.11, Cmd+F): the sidebar searches titles and messages of every chat, and
 * once a chat is open the same query also steps through the matches inside that chat.
 */
class SearchStore {
  open = $state(false);
  query = $state('');
  results = $state<ChatSearchHit[]>([]);
  busy = $state(false);
  error = $state<AppError | null>(null);
  /** Incremented to ask the search field to take focus. */
  focusRequest = $state(0);
  /** Message to jump to once the chat of a clicked search result is open. */
  pendingMessageId = $state<string | null>(null);
  /** Index into `matches` of the match being shown. */
  active = $state(0);

  titleHits = $derived(this.results.filter((r) => r.messageId === null));
  messageHits = $derived(this.results.filter((r) => r.messageId !== null));

  /** Matches of the query inside the open chat (user and assistant messages). */
  matches = $derived.by<ChatMatch[]>(() => {
    const needle = this.query.trim().toLowerCase();
    if (!this.open || !needle || !chats.current) return [];
    return chats.messages
      .filter(
        (m) =>
          (m.role === 'user' || m.role === 'assistant') && m.content.toLowerCase().includes(needle)
      )
      .map((m) => ({ messageId: m.id }));
  });
  activeMessageId = $derived(this.matches[this.active]?.messageId ?? null);

  #timer: ReturnType<typeof setTimeout> | null = null;
  #run = 0;

  show() {
    this.open = true;
    this.focusRequest++;
  }

  close() {
    this.open = false;
    this.query = '';
    this.results = [];
    this.error = null;
    this.busy = false;
    this.active = 0;
    if (this.#timer) clearTimeout(this.#timer);
    this.#run++;
  }

  toggle() {
    if (this.open) this.close();
    else this.show();
  }

  setQuery(value: string) {
    this.query = value;
    this.active = 0;
    if (this.#timer) clearTimeout(this.#timer);
    if (!value.trim()) {
      this.#run++;
      this.results = [];
      this.busy = false;
      this.error = null;
      return;
    }
    this.busy = true;
    this.#timer = setTimeout(() => void this.run(), SEARCH_DEBOUNCE_MS);
  }

  /** Runs the query now. Stale answers (a newer query was typed) are dropped. */
  async run(): Promise<void> {
    const mine = ++this.#run;
    const query = this.query.trim();
    if (!query) return;
    try {
      const hits = await searchChats(query);
      if (mine !== this.#run) return;
      this.results = hits;
      this.error = null;
    } catch (error) {
      if (mine !== this.#run) return;
      this.error = error as AppError;
      this.results = [];
    } finally {
      if (mine === this.#run) this.busy = false;
    }
  }

  next() {
    if (this.matches.length > 0) this.active = (this.active + 1) % this.matches.length;
  }

  previous() {
    if (this.matches.length > 0)
      this.active = (this.active - 1 + this.matches.length) % this.matches.length;
  }

  /** Points the in-chat cursor at a message (when a result of another chat is opened). */
  focusMessage(messageId: string | null) {
    if (!messageId) return;
    const at = this.matches.findIndex((m) => m.messageId === messageId);
    if (at >= 0) this.active = at;
  }
}

export const search = new SearchStore();
