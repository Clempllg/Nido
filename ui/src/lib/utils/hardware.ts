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
