import type { ChatDocument, FolderSummary } from '#lib/api';
import {
  getChatFolder,
  pickChatFolder,
  setChatFolder,
  createChat,
  deleteChat,
  getChat,
  listChats,
  patchModelDefaults,
  regenerate,
  renameChat,
  resetChatOptions,
  saveChatMarkdown,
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
import { isImageDataUrl, limitMessageImages } from '#lib/utils/images';
import { settings } from './settings.svelte';
import { runtime } from './runtime.svelte';
import { ui } from './ui.svelte';

/** A message as shown in the list: stored messages plus the answer being streamed. */
export interface UiMessage extends Message {
  streaming?: boolean;
  /** When the first reasoning token of a live answer arrived (unix ms). */
  reasoningStartedAt?: number;
}

/** Where option edits go: this chat only, or the model's saved defaults. */
export type OptionsScope = 'chat' | 'model';

/** How long the finished dot stays on the chat that is already open. */
const FINISHED_DOT_MS = 4000;

interface GenerationJob {
  local: boolean;
  ready: boolean;
  stopping: boolean;
}

function withLimitedImages(chat: ChatWithMessages): ChatWithMessages {
  const messages = limitMessageImages(chat.messages);
  return messages === chat.messages ? chat : { ...chat, messages };
}

class ChatsStore {
  items = $state<ChatSummary[]>([]);
  loaded = $state(false);
  /** Set when the chat list could not be read; cleared by the next successful refresh. */
  listError = $state<AppError | null>(null);
  groups = $derived(groupChats(this.items, Date.now()));

  current = $state<ChatWithMessages | null>(null);
  loadError = $state<AppError | null>(null);
  /** What Nido reads from the open chat's folder; `null` when it has none. */
  folder = $state<FolderSummary | null>(null);
  /** The open chat's folder was moved or deleted. */
  folderUnavailable = $state(false);
  folderBusy = $state(false);
  /** In-flight assistant messages by chat id. */
  streams = $state<Record<string, UiMessage>>({});
  /**
   * Chats whose answer just finished: the sidebar shows a filled dot until the chat is opened (or,
   * for the chat already open, for a few seconds).
   */
  unseen = $state<Record<string, true>>({});

  #requestedId: string | null = null;
  #openRequest = 0;
  #reloadRequest = 0;
  #opening: Promise<boolean> | null = null;
  #badgeTimers = new Map<string, ReturnType<typeof setTimeout>>();
  #generations = $state<Record<string, GenerationJob>>({});
  localGenerating = $derived(Object.values(this.#generations).some((job) => job.local));

  currentId = $derived(this.current?.chat.id ?? null);
  /** Stored messages of the open chat (does not change while an answer streams). */
  stored = $derived<UiMessage[]>(this.current?.messages ?? []);
  /** The answer being streamed into the open chat, if any. */
  live = $derived.by<UiMessage | null>(() => {
    const live = this.currentId ? this.streams[this.currentId] : undefined;
    return live && !this.stored.some((message) => message.id === live.id) ? live : null;
  });
  messages = $derived.by<UiMessage[]>(() => {
    return this.live ? [...this.stored, this.live] : this.stored;
  });
  options = $derived<ResolvedOptions | null>(this.current?.options ?? null);
  modelId = $derived(this.current?.chat.modelId ?? null);
  /** External provider of the open chat; `null` means Nido's own runtime. */
  providerId = $derived(this.current?.chat.providerId ?? null);
  /** True while the open chat is generating. */
  generating = $derived(this.current ? this.current.chat.id in this.#generations : false);

  find(id: string): ChatSummary | undefined {
    return this.items.find((c) => c.id === id);
  }

  async refreshList(): Promise<void> {
    try {
      this.items = await listChats();
      this.listError = null;
    } catch (error) {
      this.listError = error as AppError;
    } finally {
      this.loaded = true;
    }
  }

  /** Opens a chat. Resolves to false when it does not exist. */
  open(id: string): Promise<boolean> {
    this.#clearBadge(id);
    if (this.#requestedId !== id) this.close();
    if (this.current?.chat.id === id) return Promise.resolve(true);
    this.#requestedId = id;
    const request = ++this.#openRequest;
    this.loadError = null;
    const opening = getChat(id).then(
      (chat) => {
        if (request !== this.#openRequest) return false;
        this.current = withLimitedImages(chat);
        void this.#loadFolder(chat.chat.id, chat.chat.contextFolder, request);
        return true;
      },
      (error: AppError) => {
        if (request === this.#openRequest) this.loadError = error;
        return false;
      }
    );
    this.#opening = opening;
    return opening;
  }

  close() {
    const leaving = this.#requestedId;
    this.#requestedId = null;
    this.#openRequest++;
    this.#opening = null;
    this.current = null;
    this.loadError = null;
    this.folder = null;
    this.folderUnavailable = false;
    if (leaving && !settings.value.general.continueGenerationInBackground) void this.#stop(leaving);
  }

  async #loadFolder(id: string, path: string | null, request: number): Promise<void> {
    this.folder = null;
    this.folderUnavailable = false;
    if (!path) return;
    try {
      const summary = await getChatFolder(id);
      if (request === this.#openRequest) this.folder = summary;
    } catch {
      if (request !== this.#openRequest) return;
      this.folder = {
        path,
        name: path.split('/').filter(Boolean).pop() ?? path,
        files: 0,
        skipped: 0
      };
      this.folderUnavailable = true;
    }
  }

  /** Lets the user pick a folder whose files become extra context for the open chat. */
  async chooseFolder(): Promise<void> {
    const id = this.current?.chat.id;
    if (!id || this.folderBusy) return;
    try {
      const path = await pickChatFolder();
      if (path) await this.#applyFolder(id, path);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  /** Detaches the folder from the open chat. */
  async removeFolder(): Promise<void> {
    const id = this.current?.chat.id;
    if (id && !this.folderBusy) await this.#applyFolder(id, null);
  }

  async #applyFolder(id: string, path: string | null): Promise<void> {
    this.folderBusy = true;
    try {
      const summary = await setChatFolder(id, path);
      if (this.current?.chat.id !== id) return;
      this.current.chat.contextFolder = path;
      this.folder = summary;
      this.folderUnavailable = false;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    } finally {
      this.folderBusy = false;
    }
  }

  async create(modelId?: string, providerId?: string | null): Promise<string | null> {
    try {
      const chat = await createChat(modelId, providerId);
      return chat.id;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return null;
    }
  }

  async #reload(id: string): Promise<void> {
    try {
      if (this.#requestedId !== id) return;
      const request = this.#openRequest;
      const reload = ++this.#reloadRequest;
      await this.#opening;
      if (request !== this.#openRequest || this.current?.chat.id !== id) return;
      const fresh = await getChat(id);
      if (request === this.#openRequest && reload === this.#reloadRequest)
        this.current = withLimitedImages(fresh);
    } catch {
      /* the chat may have been deleted meanwhile */
    }
  }

  /** Sends a message in the open chat. The answer streams into `streams`. */
  async send(content: string, attached?: string[], documents?: ChatDocument[]): Promise<boolean> {
    const chat = this.current?.chat;
    const text = content.trim();
    // Only PNG/JPEG data URLs are ever sent or shown; anything else is dropped here.
    const images = attached?.filter(isImageDataUrl);
    if (
      !chat ||
      (!text && !images?.length && !documents?.length) ||
      this.#deleting.has(chat.id) ||
      this.generating ||
      (!chat.providerId && this.localGenerating)
    )
      return false;
    this.#generations[chat.id] = { local: !chat.providerId, ready: false, stopping: false };
    const now = Date.now();
    const optimistic: Message = {
      id: `local-${now}`,
      chatId: chat.id,
      role: 'user',
      content: text,
      ...(images?.length ? { images } : {}),
      ...(documents?.length ? { documents } : {}),
      reasoning: null,
      modelId: null,
      optionsSnapshot: null,
      tokensPerSecond: null,
      tokenCount: null,
      promptTokenCount: null,
      generatedTokenCount: null,
      status: 'complete',
      createdAt: now,
      reasoningMs: null
    };
    this.current!.messages = [...this.current!.messages, optimistic];
    try {
      const onEvent = (event: GenerationEvent) => this.#onEvent(chat.id, chat.modelId, event);
      if (documents?.length) await sendMessage(chat.id, text, onEvent, images, documents);
      else if (images?.length) await sendMessage(chat.id, text, onEvent, images);
      else await sendMessage(chat.id, text, onEvent);
      this.#readyToStop(chat.id);
      void this.refreshList();
      return true;
    } catch (error) {
      delete this.#generations[chat.id];
      await this.#reload(chat.id);
      ui.toast(errorMessage(error as AppError), 'error');
      return false;
    }
  }

  /**
   * Regenerates an answer, optionally with another installed model (loaded first). The answer
   * and everything after it are replaced. Only the last answer can be regenerated.
   */
  async regenerate(messageId: string, modelId?: string): Promise<boolean> {
    // `modelId` is always an installed (Nido) model: it moves an external chat back to Nido.
    const chat = this.current?.chat;
    if (!chat || !this.current || this.#deleting.has(chat.id) || this.generating) return false;
    const at = this.current.messages.findIndex((m) => m.id === messageId);
    if (at < 0) return false;
    const local = !!modelId || !chat.providerId;
    if (local && this.localGenerating) return false;
    this.#generations[chat.id] = { local, ready: false, stopping: false };
    try {
      if (modelId && (modelId !== chat.modelId || chat.providerId)) {
        if (runtime.activeModel !== modelId || !runtime.isReady) {
          if (!(await runtime.load(modelId))) {
            delete this.#generations[chat.id];
            return false;
          }
        }
      }
      if (!this.#generations[chat.id] || this.#generations[chat.id].stopping) {
        delete this.#generations[chat.id];
        return false;
      }
      await regenerate(messageId, modelId ?? null, (event) =>
        this.#onEvent(chat.id, modelId ?? chat.modelId, event)
      );
      this.#readyToStop(chat.id);
      // Reload the replaced history and model divider even if the user revisited during setup.
      await this.#reload(chat.id);
      void this.refreshList();
      return true;
    } catch (error) {
      delete this.#generations[chat.id];
      await this.#reload(chat.id);
      ui.toast(errorMessage(error as AppError), 'error');
      return false;
    }
  }

  /** Saves the open chat as a Markdown file; resolves to the path, or null if cancelled. */
  async exportMarkdown(): Promise<string | null> {
    const chat = this.current?.chat;
    if (!chat) return null;
    const name = (chat.title.trim() || 'chat').replace(/[\\/:*?"<>|]+/g, ' ').trim();
    try {
      return await saveChatMarkdown(chat.id, `${name}.md`);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return null;
    }
  }

  #onEvent(chatId: string, modelId: string | null, event: GenerationEvent) {
    if (!this.#generations[chatId]) return;
    const live = this.streams[chatId];
    switch (event.kind) {
      case 'started':
        this.streams[chatId] = {
          id: event.messageId,
          chatId,
          role: 'assistant',
          content: '',
          reasoning: null,
          modelId,
          optionsSnapshot: null,
          tokensPerSecond: null,
          tokenCount: null,
          promptTokenCount: null,
          generatedTokenCount: null,
          status: 'complete',
          createdAt: Date.now(),
          reasoningMs: null,
          streaming: true
        };
        break;
      case 'reasoningDelta':
        if (live) {
          live.reasoning = (live.reasoning ?? '') + event.text;
          live.reasoningStartedAt ??= Date.now();
        }
        break;
      case 'contentDelta':
        if (live) {
          // Reasoning ends when the answer starts; the stored value replaces this on reload.
          if (live.reasoningStartedAt && live.reasoningMs === null)
            live.reasoningMs = Date.now() - live.reasoningStartedAt;
          live.content += event.text;
        }
        break;
      case 'tokenProgress':
        if (live) live.generatedTokenCount = event.generatedTokenCount;
        break;
      case 'finished':
      case 'error':
        if (event.kind === 'error' && !this.#deleting.has(chatId))
          ui.toast(errorMessage(event.error), 'error');
        void this.#reload(chatId).then(() => {
          if (!this.#generations[chatId]) return;
          delete this.streams[chatId];
          delete this.#generations[chatId];
          if (!this.#deleting.has(chatId)) this.#markFinished(chatId);
          void this.refreshList();
        });
        break;
    }
  }

  #markFinished(chatId: string) {
    this.#clearBadge(chatId);
    this.unseen[chatId] = true;
    // The chat being watched needs no lasting badge: the dot confirms it, then fades away.
    if (this.current?.chat.id === chatId) {
      this.#badgeTimers.set(
        chatId,
        setTimeout(() => this.#clearBadge(chatId), FINISHED_DOT_MS)
      );
    }
  }

  #clearBadge(id: string) {
    clearTimeout(this.#badgeTimers.get(id));
    this.#badgeTimers.delete(id);
    delete this.unseen[id];
  }

  async stop(): Promise<void> {
    if (this.currentId) await this.#stop(this.currentId);
  }

  async #stop(id: string): Promise<void> {
    const job = this.#generations[id];
    if (!job || job.stopping) return;
    job.stopping = true;
    if (job.ready) await this.#requestStop(id, job);
  }

  #readyToStop(id: string) {
    const job = this.#generations[id];
    if (!job) return;
    job.ready = true;
    if (job.stopping) void this.#requestStop(id, job);
  }

  async #requestStop(id: string, job: GenerationJob): Promise<void> {
    try {
      await stopGeneration(id);
    } catch (error) {
      if (this.#generations[id] !== job) return;
      job.stopping = false;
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

  #deleting = new Set<string>();

  async remove(id: string): Promise<boolean> {
    if (this.#deleting.has(id)) return false;
    this.#deleting.add(id);
    try {
      await deleteChat(id);
      delete this.streams[id];
      delete this.#generations[id];
      this.#clearBadge(id);
      if (this.#requestedId === id) this.close();
      await this.refreshList();
      return true;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return false;
    } finally {
      this.#deleting.delete(id);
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
      if (chat.modelId !== modelId || chat.providerId) {
        const divider = await setChatModel(chat.id, modelId, null);
        if (this.current?.chat.id === chat.id) {
          this.current.chat.modelId = modelId;
          this.current.chat.providerId = null;
          if (divider) this.current.messages = [...this.current.messages, divider];
        }
        await this.#reload(chat.id);
      }
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return;
    }
    if (this.currentId === chat.id && (runtime.activeModel !== modelId || loadOptions))
      await runtime.load(modelId, loadOptions);
  }

  /**
   * Picks a model served by an external provider for the open chat (with a divider when the chat
   * has history). Nothing is loaded: the provider's server decides how to run it.
   */
  async selectProviderModel(providerId: string, modelId: string): Promise<void> {
    const chat = this.current?.chat;
    if (!chat) return;
    if (chat.modelId === modelId && chat.providerId === providerId) return;
    try {
      const divider = await setChatModel(chat.id, modelId, providerId);
      if (this.current?.chat.id === chat.id) {
        this.current.chat.modelId = modelId;
        this.current.chat.providerId = providerId;
        if (divider) this.current.messages = [...this.current.messages, divider];
      }
      await this.#reload(chat.id);
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
    }
  }

  /** Applies generation option edits instantly, to this chat or to the model's defaults. */
  async setOptions(patch: OptionsPatch, scope: OptionsScope = 'chat'): Promise<void> {
    const chat = this.current?.chat;
    if (!chat || !this.current) return;
    try {
      if (scope === 'model' && chat.modelId && !chat.providerId) {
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

  /**
   * "Save as default for this model": stores every current generation value as the model's
   * defaults and drops this chat's overrides, so the chat follows the new defaults.
   */
  async saveAsModelDefault(): Promise<boolean> {
    const chat = this.current?.chat;
    const resolved = this.current?.options;
    if (!chat?.modelId || chat.providerId || !this.current || !resolved) return false;
    const o = resolved.options;
    try {
      await patchModelDefaults(chat.modelId, {
        temperature: o.temperature,
        topP: o.topP,
        topK: o.topK,
        minP: o.minP,
        repeatPenalty: o.repeatPenalty,
        systemPrompt: o.systemPrompt ?? '',
        // A negative seed means random; 0 means no response limit.
        seed: o.seed ?? -1,
        maxTokens: o.maxTokens ?? 0,
        ...(o.thinking === null ? {} : { thinking: o.thinking })
      });
      this.current.options = await resetChatOptions(chat.id);
      return true;
    } catch (error) {
      ui.toast(errorMessage(error as AppError), 'error');
      return false;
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
