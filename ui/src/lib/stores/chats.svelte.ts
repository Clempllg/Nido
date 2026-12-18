import {
  createChat,
  deleteChat,
  getChat,
  listChats,
  patchModelDefaults,
  renameChat,
  resetChatOptions,
  sendMessage,
  setChatModel,
  setChatOptions,
  stopGeneration,
  type AppError,
  type ChatSummary,
  type ChatWithMessages,
  type GenerationEvent,
  type LoadOptions,
  type Message,
  type OptionsPatch,
  type ResolvedOptions
} from '#lib/api';
import { errorMessage } from '#lib/i18n/errors';
import { groupChats } from '#lib/utils/groupChats';
import { runtime } from './runtime.svelte';
import { ui } from './ui.svelte';

/** A message as shown in the list: stored messages plus the answer being streamed. */
export interface UiMessage extends Message {
  streaming?: boolean;
  /** Time spent reasoning, known only for live answers. */
  reasoningMs?: number;
}

/** Where option edits go: this chat only, or the model's saved defaults. */
export type OptionsScope = 'chat' | 'model';

class ChatsStore {
  items = $state<ChatSummary[]>([]);
  loaded = $state(false);
  groups = $derived(groupChats(this.items, Date.now()));

  current = $state<ChatWithMessages | null>(null);
  loadError = $state<AppError | null>(null);
  /** In-flight assistant messages by chat id. */
  streams = $state<Record<string, UiMessage>>({});

  currentId = $derived(this.current?.chat.id ?? null);
  messages = $derived.by<UiMessage[]>(() => {
    if (!this.current) return [];
    const live = this.streams[this.current.chat.id];
    return live ? [...this.current.messages, live] : this.current.messages;
  });
  options = $derived<ResolvedOptions | null>(this.current?.options ?? null);
  modelId = $derived(this.current?.chat.modelId ?? null);
  /** True while the open chat is generating. */
  generating = $derived(this.current ? this.current.chat.id in this.streams : false);

  find(id: string): ChatSummary | undefined {
    return this.items.find((c) => c.id === id);
  }

  async refreshList(): Promise<void> {
    try {
      this.items = await listChats();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    } finally {
      this.loaded = true;
    }
  }

  /** Opens a chat. Resolves to false when it does not exist. */
  async open(id: string): Promise<boolean> {
    if (this.current?.chat.id === id) return true;
    this.current = null;
    this.loadError = null;
    try {
      this.current = await getChat(id);
      return true;
    } catch (error) {
      this.current = null;
      this.loadError = error as AppError;
      return false;
    }
  }

  close() {
    this.current = null;
  }

  async create(modelId?: string): Promise<string | null> {
    try {
      const chat = await createChat(modelId);
      return chat.id;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return null;
    }
  }

  async #reload(id: string): Promise<void> {
    try {
      const fresh = await getChat(id);
      if (this.current?.chat.id === id) this.current = fresh;
    } catch {
      /* the chat may have been deleted meanwhile */
    }
  }

  /** Sends a message in the open chat. The answer streams into `streams`. */
  async send(content: string): Promise<boolean> {
    const chat = this.current?.chat;
    const text = content.trim();
    if (!chat || !text || this.generating) return false;
    const now = Date.now();
    const optimistic: Message = {
      id: `local-${now}`,
      chatId: chat.id,
      role: 'user',
      content: text,
      reasoning: null,
      modelId: null,
      optionsSnapshot: null,
      tokensPerSecond: null,
      tokenCount: null,
      status: 'complete',
      createdAt: now
    };
    this.current!.messages = [...this.current!.messages, optimistic];
    try {
      await sendMessage(chat.id, text, (event) => this.#onEvent(chat.id, event));
      void this.refreshList();
      return true;
    } catch (error) {
      await this.#reload(chat.id);
      ui.toast(errorMessage(error as AppError), 'error');
      return false;
    }
  }

  #onEvent(chatId: string, event: GenerationEvent) {
    const live = this.streams[chatId];
    switch (event.kind) {
      case 'started':
        this.streams[chatId] = {
          id: event.messageId,
          chatId,
          role: 'assistant',
          content: '',
          reasoning: null,
          modelId: this.current?.chat.modelId ?? null,
          optionsSnapshot: null,
          tokensPerSecond: null,
          tokenCount: null,
          status: 'complete',
          createdAt: Date.now(),
          streaming: true
        };
        break;
      case 'reasoningDelta':
        if (live) {
          live.reasoning = (live.reasoning ?? '') + event.text;
          live.reasoningMs = Date.now() - live.createdAt;
        }
        break;
      case 'contentDelta':
        if (live) live.content += event.text;
        break;
      case 'finished':
      case 'error':
        if (event.kind === 'error') ui.toast(errorMessage(event.error), 'error');
        void this.#reload(chatId).then(() => {
          delete this.streams[chatId];
          void this.refreshList();
        });
        break;
    }
  }

  async stop(): Promise<void> {
    const id = this.current?.chat.id;
    if (!id || !this.generating) return;
    try {
      await stopGeneration(id);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  async rename(id: string, title: string): Promise<void> {
    try {
      await renameChat(id, title);
      if (this.current?.chat.id === id) this.current.chat.title = title.trim();
      await this.refreshList();
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  async remove(id: string): Promise<boolean> {
    try {
      await deleteChat(id);
      if (this.current?.chat.id === id) this.current = null;
      delete this.streams[id];
      await this.refreshList();
      return true;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return false;
    }
  }

  /**
   * Picks the model of the open chat: stores it (with a divider when the chat has history),
   * then loads it. Loading a model unloads the previous one.
   */
  async selectModel(modelId: string, loadOptions?: LoadOptions): Promise<void> {
    const chat = this.current?.chat;
    if (!chat) return;
    try {
      if (chat.modelId !== modelId) {
        const divider = await setChatModel(chat.id, modelId);
        if (this.current?.chat.id === chat.id) {
          this.current.chat.modelId = modelId;
          if (divider) this.current.messages = [...this.current.messages, divider];
        }
        await this.#reload(chat.id);
      }
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return;
    }
    if (runtime.activeModel !== modelId || loadOptions) await runtime.load(modelId, loadOptions);
  }

  /** Applies generation option edits instantly, to this chat or to the model's defaults. */
  async setOptions(patch: OptionsPatch, scope: OptionsScope = 'chat'): Promise<void> {
    const chat = this.current?.chat;
    if (!chat || !this.current) return;
    try {
      if (scope === 'model' && chat.modelId) {
        await patchModelDefaults(chat.modelId, patch);
        // The chat now follows the model default.
        this.current.options = await resetChatOptions(chat.id);
      } else {
        this.current.options = await setChatOptions(chat.id, patch);
      }
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  /** "Reset to defaults": drops this chat's overrides. */
  async resetOptions(): Promise<void> {
    const chat = this.current?.chat;
    if (!chat || !this.current) return;
    try {
      this.current.options = await resetChatOptions(chat.id);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  /** Saves load options as the model's default (used with "Default for this model"). */
  async saveLoadDefaults(modelId: string, load: LoadOptions): Promise<void> {
    try {
      await patchModelDefaults(modelId, {}, load);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }
}

export const chats = new ChatsStore();
