import { beforeEach, describe, expect, it } from 'vitest';
import { searchModels } from '#lib/api';
import { modelDetail } from './modelDetail.svelte';
import { recommendations } from './recommendations.svelte';
import { settings } from './settings.svelte';
import { defaultSettings } from '#lib/api';

beforeEach(async () => {
  localStorage.clear();
  await settings.update(structuredClone(defaultSettings));
  modelDetail.close();
});

async function summaryOf(repoId: string) {
  const page = await searchModels({ query: repoId });
  const found = page.items.find((m) => m.repoId === repoId);
  if (!found) throw new Error(`missing mock repo ${repoId}`);
  return found;
}

describe('model detail store', () => {
  it('opens, loads details and estimates, and preselects the recommended variant', async () => {
    const summary = await summaryOf('Qwen/Qwen3-8B-GGUF');
    const pending = modelDetail.show(summary);
    expect(modelDetail.open).toBe(true);
    expect(modelDetail.loading).toBe(true);
    expect(modelDetail.summary?.repoId).toBe(summary.repoId); // header is available at once
    await pending;
    expect(modelDetail.loading).toBe(false);
    expect(modelDetail.details?.variants.length).toBeGreaterThan(0);
    expect(modelDetail.estimates.length).toBe(modelDetail.details?.variants.length);
    expect(modelDetail.recommended).not.toBeNull();
    expect(modelDetail.selectedQuant).toBe(modelDetail.recommended?.quant);
    expect(modelDetail.selected?.estimate.contextLength).toBe(8192);
  });

  it('re-estimates for another context and keeps the user selection', async () => {
    await modelDetail.show(await summaryOf('Qwen/Qwen3-8B-GGUF'));
    const before = modelDetail.selected?.estimate.totalBytes ?? 0;
    modelDetail.select('Q8_0');
    await modelDetail.setContextLength(32768);
    expect(modelDetail.contextLength).toBe(32768);
    expect(modelDetail.selectedQuant).toBe('Q8_0');
    expect(modelDetail.estimates.find((e) => e.quant === 'Q4_K_M')?.estimate.contextLength).toBe(
      32768
    );
    expect(modelDetail.selected?.estimate.totalBytes).toBeGreaterThan(before / 2);
    expect(modelDetail.estimating).toBe(false);
  });

  it('starts from the context length of the settings', async () => {
    await settings.update({ engine: { estimateContextLength: 16384 } });
    await modelDetail.show(await summaryOf('Qwen/Qwen3-4B-GGUF'));
    expect(modelDetail.contextLength).toBe(16384);
    expect(modelDetail.contextOptions).toContain(16384);
    expect(modelDetail.contextOptions).toEqual(
      [...modelDetail.contextOptions].sort((a, b) => a - b)
    );
  });

  it('reports a failure and recovers on retry', async () => {
    const summary = { ...(await summaryOf('Qwen/Qwen3-8B-GGUF')), repoId: 'nope/nope' };
    await modelDetail.show(summary);
    expect(modelDetail.error?.code).toBe('NotFound');
    expect(modelDetail.loading).toBe(false);
    await modelDetail.show(await summaryOf('Qwen/Qwen3-8B-GGUF'));
    expect(modelDetail.error).toBeNull();
    expect(modelDetail.details).not.toBeNull();
  });

  it('flags a stale (offline) answer', async () => {
    localStorage.setItem('nido.mock.offline', '1');
    await modelDetail.show(await summaryOf('Qwen/Qwen3-8B-GGUF'));
    expect(modelDetail.stale).toBe(true);
  });
});

describe('recommendations store', () => {
  it('loads once and exposes the offline state', async () => {
    recommendations.loaded = false;
    await recommendations.load();
    expect(recommendations.loaded).toBe(true);
    expect(recommendations.sections.length).toBeGreaterThan(0);
    expect(recommendations.stale).toBe(false);
    const first = recommendations.sections;
    await recommendations.load();
    expect(recommendations.sections).toBe(first); // no reload
    localStorage.setItem('nido.mock.offline', '1');
    await recommendations.load(true);
    expect(recommendations.stale).toBe(true);
  });
});
