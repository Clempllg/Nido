/**
 * Browser-only stand-in for the Tauri backend, used when the UI runs outside the app
 * (`pnpm -C ui dev`, tests, screenshots). It is never used inside Tauri.
 */
import { defaultSettings } from './defaults';
import { mergeSettings, type SettingsPatch } from './settings';
import type { HardwareProfile } from './types/HardwareProfile';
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

export async function mockInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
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
    default:
      throw new Error(`Unknown command: ${command}`);
  }
}
