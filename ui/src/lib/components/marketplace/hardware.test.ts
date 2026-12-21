import { render, screen, cleanup } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { HardwareProfile } from '#lib/api';
import type { MemoryTopology } from '#lib/api/types/MemoryTopology';
import { hardware } from '#lib/stores/hardware.svelte';
import HardwareCard from './HardwareCard.svelte';
import HardwareSection from '../settings/sections/HardwareSection.svelte';

const gib = 1024 ** 3;
function profile(memoryTopology: MemoryTopology): HardwareProfile {
  return {
    memoryTopology,
    machineName: 'Test machine',
    modelIdentifier: 'Test model',
    chipName: 'Test CPU',
    cpuPerformanceCores: 8,
    cpuEfficiencyCores: 0,
    gpuCores: 10,
    gpuDevices:
      memoryTopology.kind === 'discrete'
        ? [{ name: 'Test GPU', totalBytes: 8 * gib, freeBytes: 7 * gib, dedicated: true }]
        : [],
    memoryBandwidthGbps: memoryTopology.kind === 'unified' ? 100 : null,
    osName: 'Test OS',
    osVersion: '1'
  };
}
afterEach(() => {
  cleanup();
  hardware.profile = null;
});

describe.each([
  [
    'unified',
    { kind: 'unified', totalBytes: 16 * gib, usableBytes: 12 * gib },
    ['16 GB', '12.0 GB', '100 GB/s']
  ],
  [
    'discrete',
    { kind: 'discrete', ramBytes: 32 * gib, vramBytes: 8 * gib },
    ['Test GPU', '32 GB', '8 GB']
  ],
  ['CPU-only', { kind: 'cpuOnly', ramBytes: 32 * gib }, ['32 GB']]
] as [string, MemoryTopology, string[]][])('%s hardware', (_name, topology, expected) => {
  it.each([
    ['marketplace', HardwareCard],
    ['settings', HardwareSection]
  ] as const)('renders the %s surface', (_surface, component) => {
    hardware.profile = profile(topology);
    const { container } = render(component);
    for (const value of expected) expect(container).toHaveTextContent(value);
    if (topology.kind !== 'unified') expect(container).not.toHaveTextContent('100 GB/s');
    if (topology.kind === 'discrete') expect(container).toHaveTextContent('Test GPU');
    if (topology.kind === 'cpuOnly') expect(container).not.toHaveTextContent('VRAM');
    expect(screen.getByText(/Test machine/)).toBeInTheDocument();
  });
});

describe.each([
  ['marketplace', HardwareCard],
  ['settings', HardwareSection]
] as const)('%s discrete bandwidth', (_surface, component) => {
  it('shows a reported bandwidth', () => {
    hardware.profile = {
      ...profile({ kind: 'discrete', ramBytes: 32 * gib, vramBytes: 8 * gib }),
      memoryBandwidthGbps: 448
    };
    const { container } = render(component);
    expect(container).toHaveTextContent('448 GB/s');
  });
});
