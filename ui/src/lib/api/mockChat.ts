/**
 * Browser-only stand-in for the chat runtime (see `mock.ts`): chats persisted in localStorage,
 * a fake model-loading state machine and canned streamed answers.
 */
import { t } from '#lib/i18n/t';
import { mockListInstalled } from './mockDownloads';
import { mockProviderExists, mockProviderName } from './mockProviders';
import type { ChatDocument } from './types/ChatDocument';
import type { Chat } from './types/Chat';
import type { ChatSearchHit } from './types/ChatSearchHit';
import type { ChatSummary } from './types/ChatSummary';
import type { ChatWithMessages } from './types/ChatWithMessages';
import type { FolderSummary } from './types/FolderSummary';
import type { GenerationEvent } from './types/GenerationEvent';
import type { GenerationOptions } from './types/GenerationOptions';
import type { LoadOptions } from './types/LoadOptions';
import type { Message } from './types/Message';
import type { ModelDefaults } from './types/ModelDefaults';
import type { OptionsPatch } from './types/OptionsPatch';
import type { Preset } from './types/Preset';
import type { ResolvedOptions } from './types/ResolvedOptions';
import type { RuntimeState } from './types/RuntimeState';

const STORAGE_KEY = 'nido.mock.chats';

/** Mirrors `title_from` in nido-core: 50 characters at most, cut on a whole word with `…`. */
function titleFrom(text: string): string {
  const collapsed = text.trim().replace(/\s+/g, ' ');
  const chars = [...collapsed];
  if (chars.length <= 50) return collapsed;
  const head = chars.slice(0, 49).join('');
  const space = head.lastIndexOf(' ');
  const cut = chars[49] === ' ' || space <= 0 ? head : head.slice(0, space);
  return `${cut.replace(/[,;:.-]+$/, '')}…`;
}
const TESTING = import.meta.env.MODE === 'test';

interface Store {
  chats: Chat[];
  messages: Record<string, Message[]>;
  defaults: Record<string, ModelDefaults>;
}

function appError(code: string, message: string) {
  return { code, message, details: null };
}

let memory: Store | null = null;

function read(): Store {
  if (memory) return memory;
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY);
    if (raw) memory = JSON.parse(raw) as Store;
  } catch {
    /* start empty */
  }
  memory ??= { chats: [], messages: {}, defaults: {} };
  return memory;
}

function write() {
  try {
    globalThis.localStorage?.setItem(STORAGE_KEY, JSON.stringify(read()));
  } catch {
    /* the mock keeps working in memory */
  }
}

/** Test hook: forget every chat, default and runtime state. */
export function resetMockChats() {
  memory = { chats: [], messages: {}, defaults: {} };
  globalThis.localStorage?.removeItem(STORAGE_KEY);
  setRuntime({ kind: 'idle' });
  token++;
  for (const stop of stops.values()) stop();
}

/** Test hook: drop the in-memory cache so chats are re-read from localStorage ("app restart"). */
export function restartMockChats() {
  memory = null;
  const store = read();
  store.chats = store.chats.filter((chat) => (store.messages[chat.id]?.length ?? 0) > 0);
  write();
  token++;
  setRuntime({ kind: 'idle' });
}

let counter = 0;
function newId(): string {
  return `mock-${Date.now().toString(36)}-${(counter++).toString(36)}`;
}

// ---------- Options ----------

const PRESETS: Record<Exclude<Preset, 'custom'>, Omit<GenerationOptions, 'systemPrompt'>> = {
  precise: {
    temperature: 0.2,
    topP: 0.9,
    topK: 40,
    minP: 0.05,
    repeatPenalty: 1.05,
    seed: null,
    maxTokens: null,
    thinking: null
  },
  balanced: {
    temperature: 0.7,
    topP: 0.95,
    topK: 40,
    minP: 0.05,
    repeatPenalty: 1.1,
    seed: null,
    maxTokens: null,
    thinking: null
  },
  creative: {
    temperature: 1.0,
    topP: 0.98,
    topK: 100,
    minP: 0.02,
    repeatPenalty: 1.1,
    seed: null,
    maxTokens: null,
    thinking: null
  }
};

function presetOptions(preset: Exclude<Preset, 'custom'>): GenerationOptions {
  return { systemPrompt: null, ...PRESETS[preset] };
}

const SAMPLING = ['temperature', 'topP', 'topK', 'minP', 'repeatPenalty'] as const;

function detectPreset(o: GenerationOptions): Preset {
  for (const name of ['precise', 'balanced', 'creative'] as const) {
    if (SAMPLING.every((k) => PRESETS[name][k] === o[k])) return name;
  }
  return 'custom';
}

function applyPatch(base: ResolvedOptions, patch: OptionsPatch): ResolvedOptions {
  const options = { ...base.options };
  if (patch.preset && patch.preset !== 'custom') Object.assign(options, PRESETS[patch.preset]);
  for (const k of SAMPLING) if (patch[k] != null) (options[k] as number) = patch[k] as number;
  if (patch.systemPrompt != null)
    options.systemPrompt = patch.systemPrompt.trim() ? patch.systemPrompt : null;
  // A negative seed means "random": it clears an inherited seed.
  if (patch.seed != null) options.seed = patch.seed >= 0 ? patch.seed : null;
  if (patch.maxTokens != null) options.maxTokens = patch.maxTokens > 0 ? patch.maxTokens : null;
  if (patch.thinking != null) options.thinking = patch.thinking;
  const touches = SAMPLING.some((k) => patch[k] != null);
  const preset =
    patch.preset === 'custom'
      ? 'custom'
      : touches
        ? detectPreset(options)
        : (patch.preset ?? base.preset);
  return { preset, options };
}

function mergePatch(older: OptionsPatch | null, newer: OptionsPatch): OptionsPatch {
  const reset = !!newer.preset && newer.preset !== 'custom';
  const out: OptionsPatch = { ...(older ?? emptyPatch()) };
  for (const key of Object.keys(newer) as (keyof OptionsPatch)[]) {
    if (newer[key] != null) (out[key] as unknown) = newer[key];
  }
  if (reset) for (const k of SAMPLING) if (newer[k] == null) delete out[k];
  return out;
}

function emptyPatch(): OptionsPatch {
  return {};
}

function resolve(chat: Chat): ResolvedOptions {
  let resolved: ResolvedOptions = { preset: 'balanced', options: presetOptions('balanced') };
  const defaults = chat.modelId ? read().defaults[chat.modelId] : undefined;
  if (defaults) resolved = applyPatch(resolved, defaults.generation);
  if (chat.optionsOverride) resolved = applyPatch(resolved, chat.optionsOverride);
  return resolved;
}

// ---------- Runtime ----------

class Emitter<T> {
  #handlers = new Set<(value: T) => void>();
  subscribe(handler: (value: T) => void, initial?: T): () => void {
    this.#handlers.add(handler);
    if (initial !== undefined) handler(initial);
    return () => this.#handlers.delete(handler);
  }
  emit(value: T) {
    for (const h of [...this.#handlers]) h(value);
  }
}

let runtimeState: RuntimeState = { kind: 'idle' };
const runtimeEmitter = new Emitter<RuntimeState>();
export const mockRuntimeEvents = {
  subscribe: (handler: (state: RuntimeState) => void) =>
    runtimeEmitter.subscribe(handler, runtimeState)
};

function setRuntime(state: RuntimeState) {
  runtimeState = state;
  runtimeEmitter.emit(state);
}

let token = 0;
const LOAD_MS = TESTING ? 5 : 1800;
const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));

export function mockGetRuntimeState(): RuntimeState {
  return runtimeState;
}

export async function mockLoadModel(modelId: string, options: LoadOptions | null): Promise<void> {
  const model = mockListInstalled().find((m) => m.id === modelId);
  if (!model) throw appError('NotFound', 'Model not found');
  const mine = ++token;
  stopAll();
  const loadOptions: LoadOptions = options ??
    read().defaults[modelId]?.load ?? {
      contextLength: 8192,
      gpuLayers: 'auto',
      flashAttention: 'auto',
      threads: null,
      batchSize: null
    };
  setRuntime({ kind: 'loading', modelId, startedAtMs: Date.now(), estimatedMs: LOAD_MS });
  await delay(LOAD_MS);
  if (mine !== token) throw appError('Cancelled', 'Superseded by a newer request');
  setRuntime({ kind: 'ready', modelId, loadOptions });
}

export function mockUnloadModel() {
  token++;
  stopAll();
  setRuntime({ kind: 'idle' });
}

// ---------- Chats ----------

function summary(c: Chat): ChatSummary {
  return {
    id: c.id,
    title: c.title,
    modelId: c.modelId,
    createdAt: c.createdAt,
    updatedAt: c.updatedAt
  };
}

function mustChat(id: string): Chat {
  const chat = read().chats.find((c) => c.id === id);
  if (!chat) throw appError('NotFound', 'Chat not found');
  return chat;
}

export function mockListChats(): ChatSummary[] {
  const s = read();
  return s.chats
    .filter((c) => (s.messages[c.id]?.length ?? 0) > 0)
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .map(summary);
}

export function mockCreateChat(modelId: string | null, providerId: string | null = null): Chat {
  const s = read();
  const installed = mockListInstalled().filter((m) => m.available);
  if (providerId && !mockProviderExists(providerId))
    throw appError('NotFound', 'Provider not found');
  const picked = providerId
    ? modelId
    : (modelId ??
      (runtimeState.kind === 'ready' ? runtimeState.modelId : null) ??
      [...installed].sort((a, b) => (b.lastUsedAt ?? 0) - (a.lastUsedAt ?? 0))[0]?.id ??
      null);
  if (!providerId && modelId && !installed.some((m) => m.id === modelId))
    throw appError('NotFound', 'Model not found');
  const now = Date.now();
  const chat: Chat = {
    id: newId(),
    title: '',
    modelId: picked,
    providerId,
    optionsOverride: null,
    createdAt: now,
    updatedAt: now,
    contextFolder: null
  };
  s.chats.push(chat);
  write();
  return structuredClone(chat);
}

export function mockGetChat(id: string): ChatWithMessages {
  const chat = mustChat(id);
  return structuredClone({ chat, messages: read().messages[id] ?? [], options: resolve(chat) });
}

export function mockRenameChat(id: string, title: string) {
  const chat = mustChat(id);
  if (!title.trim()) throw appError('InvalidInput', 'Invalid chat title');
  chat.title = title.trim();
  write();
}

export function mockDeleteChat(id: string) {
  stops.get(id)?.();
  const s = read();
  s.chats = s.chats.filter((c) => c.id !== id);
  delete s.messages[id];
  write();
}

export function mockSetChatModel(
  id: string,
  modelId: string,
  providerId: string | null = null
): Message | null {
  const chat = mustChat(id);
  let label: string;
  if (providerId) {
    if (read().messages[id]?.some((message) => message.documents?.length)) {
      throw appError('DocumentsLocalOnly', 'Select a Nido model');
    }
    if (!mockProviderExists(providerId)) throw appError('NotFound', 'Provider not found');
    label = `${mockProviderName(providerId)} \u00b7 ${modelId}`;
  } else {
    const model = mockListInstalled().find((m) => m.id === modelId);
    if (!model) throw appError('NotFound', 'Model not found');
    label = model.displayName;
  }
  if (chat.modelId === modelId && (chat.providerId ?? null) === providerId) return null;
  stops.get(id)?.();
  chat.modelId = modelId;
  chat.providerId = providerId;
  chat.updatedAt = Date.now();
  const history = read().messages[id] ?? [];
  let divider: Message | null = null;
  if (history.some((m) => m.role === 'user')) {
    divider = {
      id: newId(),
      chatId: id,
      role: 'event',
      content: label,
      reasoning: null,
      modelId,
      optionsSnapshot: null,
      tokensPerSecond: null,
      tokenCount: null,
      promptTokenCount: null,
      generatedTokenCount: null,
      status: 'complete',
      createdAt: Date.now(),
      reasoningMs: null
    };
    history.push(divider);
    read().messages[id] = history;
  }
  write();
  return divider ? structuredClone(divider) : null;
}

export function mockSetChatOptions(id: string, patch: OptionsPatch): ResolvedOptions {
  const chat = mustChat(id);
  chat.optionsOverride = mergePatch(chat.optionsOverride, patch);
  write();
  return resolve(chat);
}

export function mockResetChatOptions(id: string): ResolvedOptions {
  const chat = mustChat(id);
  chat.optionsOverride = null;
  write();
  return resolve(chat);
}

function folderSummary(path: string): FolderSummary {
  return { path, name: path.split('/').filter(Boolean).pop() ?? path, files: 3, skipped: 0 };
}

export function mockSetChatFolder(id: string, path: string | null): FolderSummary | null {
  const chat = mustChat(id);
  if (path && chat.providerId)
    throw appError('DocumentsLocalOnly', 'Folder chats require a Nido model');
  chat.contextFolder = path;
  write();
  return path ? folderSummary(path) : null;
}

export function mockGetChatFolder(id: string): FolderSummary | null {
  const folder = mustChat(id).contextFolder;
  return folder ? folderSummary(folder) : null;
}

export function mockGetModelDefaults(id: string): ModelDefaults {
  return structuredClone(read().defaults[id] ?? { generation: emptyPatch(), load: null });
}

export function mockSetModelDefaults(id: string, defaults: ModelDefaults) {
  read().defaults[id] = defaults;
  write();
}

export function mockPatchModelDefaults(id: string, patch: OptionsPatch, load: LoadOptions | null) {
  const current = mockGetModelDefaults(id);
  mockSetModelDefaults(id, {
    generation: mergePatch(current.generation, patch),
    load: load ?? current.load
  });
}

// ---------- Generation ----------

const stops = new Map<string, () => void>();

function stopAll() {
  for (const stop of [...stops.values()]) stop();
}

export function mockStopGeneration(chatId: string) {
  stops.get(chatId)?.();
}

function answerFor(prompt: string): string {
  const topic = prompt.length > 60 ? `${prompt.slice(0, 57)}...` : prompt;
  return [
    `Here is a short answer about **${topic}**.`,
    '',
    `- ${t('chat.mock.local')}`,
    '- Nothing leaves your machine.',
    '- You can switch models at any time.',
    '',
    '```ts',
    'function greet(name: string): string {',
    '  return `Hello, ${name}!`;',
    '}',
    '```',
    '',
    'Let me know if you want more detail.'
  ].join('\n');
}

export function mockReadChatDocument(name: string, data: string): ChatDocument {
  if (!/\.(txt|md|csv|tsv|json|log)$/i.test(name)) {
    throw appError('DocumentUnreadable', 'The browser preview reads UTF-8 documents');
  }
  if (data.length > 4 * Math.ceil((256 * 1024) / 3)) {
    throw appError('DocumentTooLarge', 'Document exceeds the extraction limit');
  }
  let bytes: Uint8Array;
  let text: string;
  try {
    bytes = Uint8Array.from(atob(data), (character) => character.charCodeAt(0));
    text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    throw appError('DocumentUnreadable', 'No readable document text');
  }
  if (bytes.length > 256 * 1024) {
    throw appError('DocumentTooLarge', 'Document exceeds the extraction limit');
  }
  if (!text.trim() || text.includes('\0')) {
    throw appError('DocumentUnreadable', 'No readable document text');
  }
  return { name, sections: [{ page: null, text }] };
}

export async function mockSendMessage(
  chatId: string,
  content: string,
  onEvent: (event: GenerationEvent) => void,
  images: string[] = [],
  documents: ChatDocument[] = []
): Promise<string> {
  const chat = mustChat(chatId);
  const text = content.trim();
  if (!text && !images.length && !documents.length) throw appError('InvalidInput', 'Empty message');
  if (images.length && chat.providerId)
    throw appError('VisionUnavailable', 'Select a local vision model');
  if (
    chat.providerId &&
    (documents.length || read().messages[chatId]?.some((message) => message.documents?.length))
  )
    throw appError('DocumentsLocalOnly', 'Select a Nido model');
  if (!chat.providerId) assertReady(chat);
  if (stops.has(chatId)) throw appError('InvalidInput', 'This chat is already generating');
  const history = (read().messages[chatId] ??= []);
  const now = Date.now();
  if (!history.some((m) => m.role === 'user')) {
    chat.title = /^`{3,}[a-z]+ nido-snippet=/.test(text)
      ? 'Code snippet'
      : titleFrom(text) || 'Image chat';
  }
  history.push({
    id: newId(),
    chatId,
    role: 'user',
    content: text,
    ...(images.length ? { images } : {}),
    ...(documents.length ? { documents } : {}),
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
  });
  chat.updatedAt = now;
  write();
  return stream(chat, text, onEvent);
}

function assertReady(chat: Chat, modelId: string | null = chat.modelId) {
  if (runtimeState.kind !== 'ready' || runtimeState.modelId !== modelId) {
    throw appError('ModelLoadFailed', 'The chat model is not loaded');
  }
}

/** Regenerates an answer: it and everything after it are replaced (SPEC 6.5). */
export async function mockRegenerate(
  messageId: string,
  modelId: string | null,
  onEvent: (event: GenerationEvent) => void,
  providerId: string | null = null
): Promise<string> {
  const s = read();
  const chatId = Object.keys(s.messages).find((id) =>
    s.messages[id]!.some((m) => m.id === messageId)
  );
  if (!chatId) throw appError('NotFound', 'Message not found');
  const chat = mustChat(chatId);
  const history = s.messages[chatId]!;
  const at = history.findIndex((m) => m.id === messageId);
  if (history[at]!.role !== 'assistant')
    throw appError('InvalidInput', 'Only answers can be regenerated');
  if (stops.has(chatId)) throw appError('InvalidInput', 'This chat is already generating');
  const target = modelId ?? chat.modelId;
  const targetProvider = modelId ? providerId : (chat.providerId ?? null);
  if (targetProvider && history.some((message) => message.documents?.length)) {
    throw appError('DocumentsLocalOnly', 'Select a Nido model');
  }
  if (!targetProvider) assertReady(chat, target);
  const prompt = [...history.slice(0, at)].reverse().find((m) => m.role === 'user')?.content ?? '';
  s.messages[chatId] = history.slice(0, at);
  if (target && (target !== chat.modelId || targetProvider !== (chat.providerId ?? null)))
    mockSetChatModel(chatId, target, targetProvider);
  return stream(chat, prompt, onEvent);
}

/** Streams a canned answer into the chat and stores it when done. */
function stream(chat: Chat, prompt: string, onEvent: (event: GenerationEvent) => void): string {
  const chatId = chat.id;
  const s = read();
  const resolved = resolve(chat);
  const messageId = newId();
  const modelId = chat.modelId;
  let stopped = false;
  stops.set(chatId, () => (stopped = true));
  onEvent({ kind: 'started', messageId });
  void (async () => {
    const pause = TESTING ? 0 : 18;
    let answer = '';
    let reasoning = '';
    let reasoningMs: number | null = null;
    let generatedTokenCount = 0;
    const reportToken = () =>
      onEvent({ kind: 'tokenProgress', generatedTokenCount: ++generatedTokenCount });
    const thinkStart = Date.now();
    // Like a Qwen3-style template: thinking is on unless the user turned it off.
    const supports = mockListInstalled().find((m) => m.id === chat.modelId)?.supportsThinking;
    if (resolved.options.thinking ?? supports) {
      for (const word of 'Let me think about this step by step. '.split(/(?<= )/)) {
        if (stopped) break;
        reasoning += word;
        onEvent({ kind: 'reasoningDelta', text: word });
        reportToken();
        await delay(pause);
      }
      reasoningMs = Date.now() - thinkStart;
    }
    const words = answerFor(prompt).split(/(?<=\s)/);
    for (const word of words) {
      if (stopped) break;
      answer += word;
      onEvent({ kind: 'contentDelta', text: word });
      reportToken();
      await delay(pause);
    }
    stops.delete(chatId);
    if (!s.chats.some((chat) => chat.id === chatId)) return;
    const tps = 42.5;
    (s.messages[chatId] ??= []).push({
      id: messageId,
      chatId,
      role: 'assistant',
      content: answer,
      reasoning: reasoning || null,
      modelId,
      optionsSnapshot: resolved.options,
      tokensPerSecond: stopped ? null : tps,
      tokenCount: stopped ? null : words.length,
      promptTokenCount: null,
      generatedTokenCount: stopped ? null : generatedTokenCount,
      status: stopped ? 'stopped' : 'complete',
      createdAt: Date.now(),
      reasoningMs
    });
    chat.updatedAt = Date.now();
    write();
    onEvent({
      kind: 'finished',
      tokensPerSecond: stopped ? null : tps,
      tokenCount: stopped ? null : words.length,
      promptTokenCount: null,
      generatedTokenCount: stopped ? null : generatedTokenCount,
      stopped
    });
  })();
  return messageId;
}

// ---------- Search and export ----------

const SNIPPET_RADIUS = 60;

function snippet(text: string, needle: string): string {
  const flat = text.replace(/[*`#>]+/g, '').replace(/\s+/g, ' ');
  const at = Math.max(0, flat.toLowerCase().indexOf(needle.toLowerCase()));
  const from = Math.max(0, at - SNIPPET_RADIUS);
  const to = Math.min(flat.length, at + needle.length + SNIPPET_RADIUS);
  return `${from > 0 ? '…' : ''}${flat.slice(from, to)}${to < flat.length ? '…' : ''}`;
}

export function mockSearchChats(query: string): ChatSearchHit[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const s = read();
  const visible = s.chats.filter((c) => (s.messages[c.id]?.length ?? 0) > 0);
  const byRecent = [...visible].sort((a, b) => b.updatedAt - a.updatedAt);
  const titles = byRecent
    .filter((c) => c.title.toLowerCase().includes(needle))
    .map<ChatSearchHit>((c) => ({
      chatId: c.id,
      title: c.title,
      messageId: null,
      snippet: c.title,
      updatedAt: c.updatedAt
    }));
  const messages = byRecent.flatMap((c) =>
    (s.messages[c.id] ?? [])
      .filter(
        (m) =>
          (m.role === 'user' || m.role === 'assistant') && m.content.toLowerCase().includes(needle)
      )
      .map<ChatSearchHit>((m) => ({
        chatId: c.id,
        title: c.title,
        messageId: m.id,
        snippet: snippet(m.content, query.trim()),
        updatedAt: c.updatedAt
      }))
  );
  return [...titles, ...messages].slice(0, 50);
}

export function mockExportChatMarkdown(id: string): string {
  const chat = mustChat(id);
  const names = new Map(mockListInstalled().map((m) => [m.id, m.displayName]));
  const parts = [`# ${chat.title.trim() || 'Untitled chat'}`];
  for (const m of read().messages[id] ?? []) {
    if (m.role === 'user') parts.push(`## You\n\n${m.content.trimEnd()}`);
    else if (m.role === 'event') parts.push(`---\n\n*Switched to ${m.content}*\n\n---`);
    else if (m.role === 'assistant') {
      const name = m.modelId ? (names.get(m.modelId) ?? m.modelId) : null;
      let block = `## Assistant${name ? ` (${name})` : ''}\n\n`;
      if (m.reasoning?.trim()) {
        const summary =
          m.reasoningMs != null ? `Thought for ${Math.round(m.reasoningMs / 1000)}s` : 'Thoughts';
        block += `<details>\n<summary>${summary}</summary>\n\n${m.reasoning.trim()}\n\n</details>\n\n`;
      }
      parts.push(block + m.content.trimEnd());
    }
  }
  return parts.join('\n\n') + '\n';
}
