export { call, isTauri, toAppError } from './client';
export { defaultSettings } from './defaults';
export { getSettings, updateSettings, mergeSettings } from './settings';
export type { SettingsPatch, DeepPartial } from './settings';
export { getHardwareProfile, getMemorySnapshot, rescanHardware } from './hardware';
export {
  searchModels,
  getModelDetails,
  estimateVariant,
  estimateVariants,
  quickRating,
  getRecommendations
} from './catalog';
export {
  startDownload,
  pauseDownload,
  resumeDownload,
  cancelDownload,
  listDownloads,
  cleanupIncompleteDownloads,
  subscribeDownloads
} from './downloads';
export {
  listInstalledModels,
  deleteModel,
  revealModelInFinder,
  getDiskUsage,
  revealModelsDirectory,
  pickModelsDirectory,
  setHfToken,
  hasHfToken,
  estimateInstalledModels,
  scanImportableModels,
  importModels
} from './models';
export {
  listProviders,
  addProvider,
  updateProvider,
  removeProvider,
  testProvider,
  testProviderDraft,
  listProviderModels,
  detectProviders
} from './providers';
export { getRuntimeState, loadModel, unloadModel, subscribeRuntime } from './runtime';
export {
  listChats,
  createChat,
  getChat,
  renameChat,
  deleteChat,
  setChatModel,
  setChatOptions,
  resetChatOptions,
  getModelDefaults,
  setModelDefaults,
  patchModelDefaults,
  sendMessage,
  readChatDocument,
  setChatFolder,
  getChatFolder,
  pickChatFolder,
  regenerate,
  exportChatMarkdown,
  saveChatMarkdown,
  searchChats,
  stopGeneration
} from './chats';
export { onMenuAction } from './events';
export type { MenuAction } from './events';
export {
  setNativeTheme,
  setMenuState,
  openExternal,
  openLogsFolder,
  readThirdPartyNotices
} from './system';

export type { AppError } from './types/AppError';
export type { ErrorCode } from './types/ErrorCode';
export type { FolderSummary } from './types/FolderSummary';
export type { Settings } from './types/Settings';
export type { HardwareProfile } from './types/HardwareProfile';
export type { GpuDevice } from './types/GpuDevice';
export type { MemorySnapshot } from './types/MemorySnapshot';
export type { AccentColor } from './types/AccentColor';
export type { Density } from './types/Density';
export type { Theme } from './types/Theme';
export type { ReduceMotion } from './types/ReduceMotion';
export type { TextSize } from './types/TextSize';
export type { DefaultPreset } from './types/DefaultPreset';
export type { NewChatModel } from './types/NewChatModel';
export type { DiskUsage } from './types/DiskUsage';
export type { DownloadEvent } from './types/DownloadEvent';
export type { DownloadJob } from './types/DownloadJob';
export type { DownloadState } from './types/DownloadState';
export type { InstalledFile } from './types/InstalledFile';
export type { InstalledModel } from './types/InstalledModel';
export type { JobId } from './types/JobId';
export type { Estimate } from './types/Estimate';
export type { ModelDetails } from './types/ModelDetails';
export type { ModelFormat } from './types/ModelFormat';
export type { ModelSummary } from './types/ModelSummary';
export type { Page } from './types/Page';
export type { Quant } from './types/Quant';
export type { QuantVariant } from './types/QuantVariant';
export type { GgufFile } from './types/GgufFile';
export type { QuickRating } from './types/QuickRating';
export type { Rating } from './types/Rating';
export type { RecommendationSection } from './types/RecommendationSection';
export type { RecommendedModel } from './types/RecommendedModel';
export type { SearchQuery } from './types/SearchQuery';
export type { SearchSort } from './types/SearchSort';
export type { SectionId } from './types/SectionId';
export type { VariantEstimate } from './types/VariantEstimate';
export type { Chat } from './types/Chat';
export type { ChatSearchHit } from './types/ChatSearchHit';
export type { ChatSummary } from './types/ChatSummary';
export type { InstalledEstimate } from './types/InstalledEstimate';
export type { ChatWithMessages } from './types/ChatWithMessages';
export type { FlashAttention } from './types/FlashAttention';
export type { GenerationEvent } from './types/GenerationEvent';
export type { GenerationOptions } from './types/GenerationOptions';
export type { GpuLayers } from './types/GpuLayers';
export type { LoadOptions } from './types/LoadOptions';
export type { ChatDocument } from './types/ChatDocument';
export type { Message } from './types/Message';
export type { MessageRole } from './types/MessageRole';
export type { MessageStatus } from './types/MessageStatus';
export type { ModelDefaults } from './types/ModelDefaults';
export type { OptionsPatch } from './types/OptionsPatch';
export type { Preset } from './types/Preset';
export type { ResolvedOptions } from './types/ResolvedOptions';
export type { RuntimeState } from './types/RuntimeState';
export type { ModelSource } from './types/ModelSource';
export type { ImportCandidate } from './types/ImportCandidate';
export type { ImportScan } from './types/ImportScan';
export type { ImportResult } from './types/ImportResult';
export type { ProviderKind } from './types/ProviderKind';
export type { ConnectionStatus } from './types/ConnectionStatus';
export type { ProviderConfig } from './types/ProviderConfig';
export type { NewProvider } from './types/NewProvider';
export type { ProviderPatch } from './types/ProviderPatch';
export type { ConnectionTest } from './types/ConnectionTest';
export type { ProviderModel } from './types/ProviderModel';
export type { DetectedProvider } from './types/DetectedProvider';
