import { isImageDataUrl } from '#lib/utils/images';
import { call, isTauri } from './client';
import type { ChatDocument } from './types/ChatDocument';
import type { Chat } from './types/Chat';
import type { ChatSearchHit } from './types/ChatSearchHit';
import type { ChatSummary } from './types/ChatSummary';
import type { ChatWithMessages } from './types/ChatWithMessages';
import type { FolderSummary } from './types/FolderSummary';
import type { GenerationEvent } from './types/GenerationEvent';
import type { LoadOptions } from './types/LoadOptions';
import type { Message } from './types/Message';
import type { ModelDefaults } from './types/ModelDefaults';
import type { OptionsPatch } from './types/OptionsPatch';
import type { ResolvedOptions } from './types/ResolvedOptions';

export function listChats(): Promise<ChatSummary[]> {
  return call<ChatSummary[]>('list_chats');
}

/** Creates a chat; with `providerId`, `modelId` names a model served by that provider. */
export function createChat(modelId?: string, providerId?: string | null): Promise<Chat> {
  return call<Chat>('create_chat', { modelId: modelId ?? null, providerId: providerId ?? null });
}

export function getChat(id: string): Promise<ChatWithMessages> {
  return call<ChatWithMessages>('get_chat', { id });
}

export function renameChat(id: string, title: string): Promise<void> {
  return call<void>('rename_chat', { id, title });
}

export function deleteChat(id: string): Promise<void> {
  return call<void>('delete_chat', { id });
}

/**
 * Changes the chat's model and provider (`null`: Nido's own runtime); resolves to the divider
 * message when one was inserted.
 */
export function setChatModel(
  id: string,
  modelId: string,
  providerId: string | null = null
): Promise<Message | null> {
  return call<Message | null>('set_chat_model', { id, modelId, providerId });
}

/** Merges a partial update into the chat's options; resolves to the effective options. */
export function setChatOptions(id: string, patch: OptionsPatch): Promise<ResolvedOptions> {
  return call<ResolvedOptions>('set_chat_options', { id, patch });
}

/** Drops the chat's overrides; resolves to the effective options. */
export function resetChatOptions(id: string): Promise<ResolvedOptions> {
  return call<ResolvedOptions>('reset_chat_options', { id });
}

export function getModelDefaults(id: string): Promise<ModelDefaults> {
  return call<ModelDefaults>('get_model_defaults', { id });
}

export function setModelDefaults(id: string, defaults: ModelDefaults): Promise<void> {
  return call<void>('set_model_defaults', { id, defaults });
}

/** Merges generation and/or load options into a model's saved defaults. */
export function patchModelDefaults(
  id: string,
  patch: OptionsPatch,
  load?: LoadOptions
): Promise<void> {
  return call<void>('patch_model_defaults', { id, patch, load: load ?? null });
}

/** Attaches a local folder to a chat as extra context (`null` detaches it). */
export function setChatFolder(id: string, path: string | null): Promise<FolderSummary | null> {
  return call<FolderSummary | null>('set_chat_folder', { id, path });
}

/** What Nido reads from the chat's folder; `null` when the chat has no folder. */
export function getChatFolder(id: string): Promise<FolderSummary | null> {
  return call<FolderSummary | null>('get_chat_folder', { id });
}

/** Opens the native folder picker; resolves to `null` when cancelled. */
export function pickChatFolder(): Promise<string | null> {
  return call<string | null>('pick_chat_folder');
}

/** Extracts a selected document in the local backend. */
export async function readChatDocument(name: string, data: string): Promise<ChatDocument> {
  if (!isTauri()) {
    const { mockReadChatDocument } = await import('./mockChat');
    return mockReadChatDocument(name, data);
  }
  return call<ChatDocument>('read_chat_document', { name, data });
}

/**
 * Sends a user message. `onEvent` receives the streamed answer (a Tauri `Channel` in the app,
 * the in-memory mock in a browser). Resolves to the assistant message id once generation began.
 */
export async function sendMessage(
  chatId: string,
  content: string,
  onEvent: (event: GenerationEvent) => void,
  images?: string[],
  documents?: ChatDocument[]
): Promise<string> {
  if (images?.some((image) => !isImageDataUrl(image))) {
    throw {
      code: 'InvalidInput',
      message: 'Only PNG and JPEG images can be attached',
      details: null
    };
  }
  if (!isTauri()) {
    const { mockSendMessage } = await import('./mockChat');
    return mockSendMessage(chatId, content, onEvent, images, documents);
  }
  const { Channel } = await import('@tauri-apps/api/core');
  const channel = new Channel<GenerationEvent>();
  channel.onmessage = onEvent;
  return call<string>('send_message', {
    chatId,
    content,
    channel,
    ...(images?.length ? { images } : {}),
    ...(documents?.length ? { documents } : {})
  });
}

/**
 * Regenerates an assistant answer (the answer and what follows it are replaced). With
 * `modelId` the chat switches to that model first, which must already be loaded.
 */
export async function regenerate(
  messageId: string,
  modelId: string | null,
  onEvent: (event: GenerationEvent) => void,
  providerId: string | null = null
): Promise<string> {
  if (!isTauri()) {
    const { mockRegenerate } = await import('./mockChat');
    return mockRegenerate(messageId, modelId, onEvent, providerId);
  }
  const { Channel } = await import('@tauri-apps/api/core');
  const channel = new Channel<GenerationEvent>();
  channel.onmessage = onEvent;
  return call<string>('regenerate', { messageId, modelId, providerId, channel });
}

/** The chat as a Markdown document. */
export function exportChatMarkdown(id: string): Promise<string> {
  return call<string>('export_chat_markdown', { id });
}

/** Asks where to save the chat as Markdown; resolves to the path, or `null` if cancelled. */
export function saveChatMarkdown(id: string, suggestedName: string): Promise<string | null> {
  return call<string | null>('save_chat_markdown', { id, suggestedName });
}

/** Searches chat titles and messages. */
export function searchChats(query: string): Promise<ChatSearchHit[]> {
  return call<ChatSearchHit[]>('search_chats', { query });
}

export function stopGeneration(chatId: string): Promise<void> {
  return call<void>('stop_generation', { chatId });
}
