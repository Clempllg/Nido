/**
 * Browser-only stand-in for the Tauri backend, used when the UI runs outside the app
 * (`pnpm -C ui dev`, tests, screenshots). It is never used inside Tauri.
 */
import { t } from '#lib/i18n/t';
import { defaultSettings } from './defaults';
import {
  mockCreateChat,
  mockExportChatMarkdown,
  mockSearchChats,
  mockDeleteChat,
  mockGetChat,
  mockGetModelDefaults,
  mockGetRuntimeState,
  mockListChats,
  mockLoadModel,
  mockPatchModelDefaults,
  mockRenameChat,
  mockResetChatOptions,
  mockSetChatFolder,
  mockGetChatFolder,
  mockSetChatModel,
  mockSetChatOptions,
  mockSetModelDefaults,
  mockStopGeneration,
  mockUnloadModel
} from './mockChat';
import { mockEstimateInstalled } from './mockDownloads';
import {
  mockAddProvider,
  mockDetectProviders,
  mockImportModels,
  mockListProviders,
  mockProviderModels,
  mockRemoveProvider,
  mockScanImportable,
  mockTestDraft,
  mockTestProvider,
  mockUpdateProvider
} from './mockProviders';
import type { NewProvider } from './types/NewProvider';
import type { ProviderKind } from './types/ProviderKind';
import type { ProviderPatch } from './types/ProviderPatch';
import type { LoadOptions } from './types/LoadOptions';
import type { ModelDefaults } from './types/ModelDefaults';
import type { OptionsPatch } from './types/OptionsPatch';
import {
  configureMockDownloads,
  mockCancel,
  mockCleanup,
  mockDeleteModel,
  mockDiskUsage,
  mockHasToken,
  mockListDownloads,
  mockListInstalled,
  mockPause,
  mockResume,
  mockSetToken,
  mockStartDownload
} from './mockDownloads';
import {
  mockDetails,
  mockEstimateVariant,
  mockEstimateVariants,
  mockQuickRating,
  mockRecommendations,
  mockSearch
} from './mockCatalog';
import { mergeSettings, type SettingsPatch } from './settings';
import type { HardwareProfile } from './types/HardwareProfile';
import type { SearchQuery } from './types/SearchQuery';
import type { MemorySnapshot } from './types/MemorySnapshot';
import type { Settings } from './types/Settings';

const STORAGE_KEY = 'nido.mock.settings';
const GIB = 1024 ** 3;

const mockProfile: HardwareProfile = {
  machineName: t('settings.hardware.preview.machine'),
  modelIdentifier: t('common.unknown'),
  chipName: t('settings.hardware.preview.chip'),
  cpuPerformanceCores: 6,
  cpuEfficiencyCores: 6,
  gpuCores: 18,
  gpuDevices: [],
  memoryTopology: { kind: 'unified', totalBytes: 18 * GIB, usableBytes: 13.5 * GIB },
  memoryBandwidthGbps: 150,
  osName: t('common.unknown'),
  osVersion: ''
};

function readSettings(): Settings {
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY);
    if (raw) return mergeSettings(defaultSettings, JSON.parse(raw) as SettingsPatch);
  } catch {
    /* fall through to defaults */
  }
  return defaultSettings;
}

function optionalNumber(v: unknown): number | undefined {
  return typeof v === 'number' ? v : undefined;
}

const CATALOG_COMMANDS = new Set([
  'search_models',
  'get_model_details',
  'estimate_variants',
  'estimate_variant',
  'quick_rating',
  'get_recommendations'
]);

export async function mockInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const current = readSettings();
  configureMockDownloads({
    concurrent: current.downloads.concurrent,
    directory: current.models.directory
  });
  // Network-like latency outside tests so loading states are visible in the browser preview.
  if (CATALOG_COMMANDS.has(command) && import.meta.env.MODE !== 'test') {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  switch (command) {
    case 'get_settings':
      return readSettings() as T;
    case 'update_settings': {
      const next = mergeSettings(readSettings(), (args?.patch ?? {}) as SettingsPatch);
      globalThis.localStorage?.setItem(STORAGE_KEY, JSON.stringify(next));
      return next as T;
    }
    case 'get_hardware_profile':
    case 'rescan_hardware':
      return mockProfile as T;
    case 'get_memory_snapshot':
      return { availableBytes: 9 * GIB, usedBytes: 9 * GIB } satisfies MemorySnapshot as T;
    case 'hf_retry_after_seconds':
      return 0 as T;
    case 'search_models':
      return mockSearch((args?.query ?? {}) as Partial<SearchQuery>) as T;
    case 'get_model_details':
      return mockDetails(String(args?.repoId)) as T;
    case 'estimate_variants':
      return mockEstimateVariants(String(args?.repoId), optionalNumber(args?.contextLength)) as T;
    case 'estimate_variant':
      return mockEstimateVariant(
        String(args?.repoId),
        String(args?.quant),
        optionalNumber(args?.contextLength)
      ) as T;
    case 'quick_rating':
      return mockQuickRating(String((args?.summary as { repoId: string })?.repoId)) as T;
    case 'get_recommendations':
      return mockRecommendations() as T;
    case 'start_download':
      return mockStartDownload(String(args?.repoId), String(args?.quant)) as T;
    case 'pause_download':
      mockPause(String(args?.id));
      return undefined as T;
    case 'resume_download':
      mockResume(String(args?.id));
      return undefined as T;
    case 'cancel_download':
      mockCancel(String(args?.id));
      return undefined as T;
    case 'list_downloads':
      return mockListDownloads() as T;
    case 'cleanup_incomplete_downloads':
      return mockCleanup() as T;
    case 'subscribe_downloads':
      return undefined as T;
    case 'list_installed_models':
      return mockListInstalled() as T;
    case 'delete_model':
      if (mockGetRuntimeState().kind !== 'idle') {
        const state = mockGetRuntimeState();
        if ('modelId' in state && state.modelId === args?.id) mockUnloadModel();
      }
      mockDeleteModel(String(args?.id));
      return undefined as T;
    case 'get_runtime_state':
      return mockGetRuntimeState() as T;
    case 'subscribe_runtime':
      return undefined as T;
    case 'load_model':
      await mockLoadModel(String(args?.modelId), (args?.loadOptions ?? null) as LoadOptions | null);
      return undefined as T;
    case 'unload_model':
      mockUnloadModel();
      return undefined as T;
    case 'list_chats':
      return mockListChats() as T;
    case 'create_chat':
      return mockCreateChat(
        (args?.modelId ?? null) as string | null,
        (args?.providerId ?? null) as string | null
      ) as T;
    case 'get_chat':
      return mockGetChat(String(args?.id)) as T;
    case 'rename_chat':
      mockRenameChat(String(args?.id), String(args?.title));
      return undefined as T;
    case 'delete_chat':
      mockDeleteChat(String(args?.id));
      return undefined as T;
    case 'set_chat_model':
      return mockSetChatModel(
        String(args?.id),
        String(args?.modelId),
        (args?.providerId ?? null) as string | null
      ) as T;
    case 'set_chat_options':
      return mockSetChatOptions(String(args?.id), args?.patch as OptionsPatch) as T;
    case 'reset_chat_options':
      return mockResetChatOptions(String(args?.id)) as T;
    case 'set_chat_folder':
      return mockSetChatFolder(String(args?.id), (args?.path ?? null) as string | null) as T;
    case 'get_chat_folder':
      return mockGetChatFolder(String(args?.id)) as T;
    case 'pick_chat_folder':
      return '/Users/demo/Notes' as T;
    case 'get_model_defaults':
      return mockGetModelDefaults(String(args?.id)) as T;
    case 'set_model_defaults':
      mockSetModelDefaults(String(args?.id), args?.defaults as ModelDefaults);
      return undefined as T;
    case 'patch_model_defaults':
      mockPatchModelDefaults(
        String(args?.id),
        args?.patch as OptionsPatch,
        (args?.load ?? null) as LoadOptions | null
      );
      return undefined as T;
    case 'export_chat_markdown':
      return mockExportChatMarkdown(String(args?.id)) as T;
    case 'save_chat_markdown':
      return null as T;
    case 'search_chats':
      return mockSearchChats(String(args?.query ?? '')) as T;
    case 'estimate_installed_models':
      return mockEstimateInstalled(optionalNumber(args?.contextLength)) as T;
    case 'open_logs_folder':
      return undefined as T;
    case 'read_third_party_notices':
      return '# Third-party notices\n\nPreview build: the full notices ship with the app.' as T;
    case 'stop_generation':
      mockStopGeneration(String(args?.chatId));
      return undefined as T;
    case 'reveal_model_in_finder':
    case 'reveal_models_directory':
      return undefined as T;
    case 'get_disk_usage':
      return mockDiskUsage() as T;
    case 'pick_models_directory':
      return '/Users/you/Documents/Nido models' as T;
    case 'set_hf_token':
      mockSetToken((args?.token ?? null) as string | null);
      return undefined as T;
    case 'has_hf_token':
      return mockHasToken() as T;
    case 'list_providers':
      return mockListProviders() as T;
    case 'add_provider':
      return mockAddProvider(args?.provider as NewProvider) as T;
    case 'update_provider':
      return mockUpdateProvider(String(args?.id), args?.patch as ProviderPatch) as T;
    case 'remove_provider':
      mockRemoveProvider(String(args?.id));
      return undefined as T;
    case 'test_provider':
      return mockTestProvider(String(args?.id)) as T;
    case 'test_provider_draft':
      return mockTestDraft(args?.kind as ProviderKind, String(args?.baseUrl)) as T;
    case 'list_provider_models':
      return mockProviderModels(String(args?.id)) as T;
    case 'detect_providers':
      return mockDetectProviders() as T;
    case 'scan_importable_models':
      return mockScanImportable((args?.customDir ?? null) as string | null) as T;
    case 'import_models':
      return mockImportModels((args?.keys ?? []) as string[]) as T;
    default:
      throw new Error(`Unknown command: ${command}`);
  }
}
