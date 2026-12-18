import { call } from './client';
import type { HardwareProfile } from './types/HardwareProfile';
import type { MemorySnapshot } from './types/MemorySnapshot';

export function getHardwareProfile(): Promise<HardwareProfile> {
  return call<HardwareProfile>('get_hardware_profile');
}

export function getMemorySnapshot(): Promise<MemorySnapshot> {
  return call<MemorySnapshot>('get_memory_snapshot');
}

export function rescanHardware(): Promise<HardwareProfile> {
  return call<HardwareProfile>('rescan_hardware');
}
