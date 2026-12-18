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
  hasHfToken
} from './models';
export { onMenuAction } from './events';
export type { MenuAction } from './events';
export { setNativeTheme, openExternal } from './system';

export type { AppError } from './types/AppError';
export type { ErrorCode } from './types/ErrorCode';
export type { Settings } from './types/Settings';
export type { HardwareProfile } from './types/HardwareProfile';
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
