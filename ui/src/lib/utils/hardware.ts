import type { HardwareProfile } from '#lib/api';
import type { MemoryTopology } from '#lib/api/types/MemoryTopology';

/** Values displayed for system memory and the model's usable memory budget. */
export function memoryAmounts(topology: MemoryTopology): { total: number; usable: number } {
  switch (topology.kind) {
    case 'unified':
      return { total: topology.totalBytes, usable: topology.usableBytes };
    case 'discrete':
      return { total: topology.ramBytes, usable: topology.vramBytes };
    case 'cpuOnly':
      return { total: topology.ramBytes, usable: topology.ramBytes };
  }
}

/** GPU name associated with the displayed memory budget. */
export function hardwareGpuName(profile: HardwareProfile): string | undefined {
  const { gpuDevices, memoryTopology } = profile;
  if (memoryTopology.kind === 'discrete') {
    // The Rust detector picks the last device when multiple GPUs share the largest VRAM.
    return gpuDevices.findLast(
      (device) => device.dedicated && device.totalBytes === memoryTopology.vramBytes
    )?.name;
  }
  return gpuDevices.map((device) => device.name).join(', ') || undefined;
}
