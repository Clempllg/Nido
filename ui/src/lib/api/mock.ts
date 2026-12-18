/**
 * Browser-only stand-in for the Tauri backend, used when the UI runs outside the app
 * (`pnpm -C ui dev`, tests, screenshots). It is never used inside Tauri.
 */
import { defaultSettings } from './defaults';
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
  machineName: 'MacBook Pro (browser preview)',
  modelIdentifier: 'Mac15,7',
  chipName: 'Apple M3 Pro',
  chip: { generation: 3, tier: 'Pro' },
  cpuPerformanceCores: 6,
  cpuEfficiencyCores: 6,
  gpuCores: 18,
  totalMemoryBytes: 18 * GIB,
  gpuWorkingSetBytes: 13.5 * GIB,
  memoryBandwidthGbps: 150,
  macosVersion: '15.1'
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
      return mockQuickRating(String(args?.repoId)) as T;
    case 'get_recommendations':
      return mockRecommendations() as T;
    default:
      throw new Error(`Unknown command: ${command}`);
  }
}
