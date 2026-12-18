import { beforeEach, describe, expect, it } from 'vitest';
import {
  estimateVariant,
  estimateVariants,
  getModelDetails,
  getRecommendations,
  quickRating,
  searchModels
} from './index';

beforeEach(() => localStorage.clear());

describe('catalog commands (mock backend)', () => {
  it('searches, filters and pages', async () => {
    const first = await searchModels({ query: 'qwen' });
    expect(first.items.length).toBeGreaterThan(0);
    expect(first.items.every((m) => m.repoId.toLowerCase().includes('qwen'))).toBe(true);
    expect(first.stale).toBe(false);
    const all = await searchModels({});
    expect(all.nextCursor).not.toBeNull();
    const second = await searchModels({ cursor: all.nextCursor });
    expect(second.items.map((m) => m.repoId)).not.toEqual(all.items.map((m) => m.repoId));
    const downloads = all.items.map((m) => m.downloads);
    expect([...downloads].sort((a, b) => b - a)).toEqual(downloads);
  });

  it('filters by task and flags the offline cache', async () => {
    const vision = await searchModels({ task: 'image-text-to-text' });
    expect(vision.items.every((m) => m.pipelineTag === 'image-text-to-text')).toBe(true);
    localStorage.setItem('nido.mock.offline', '1');
    expect((await searchModels({})).stale).toBe(true);
  });

  it('returns details whose variants line up with the estimates', async () => {
    const details = await getModelDetails('Qwen/Qwen3-8B-GGUF');
    const estimates = await estimateVariants('Qwen/Qwen3-8B-GGUF', 8192);
    expect(estimates.map((e) => e.quant)).toEqual(details.variants.map((v) => v.quant));
    expect(estimates.filter((e) => e.recommended)).toHaveLength(1);
    expect(details.readmeMarkdown).toContain('Qwen3-8B-GGUF');
  });

  it('a longer context costs more memory', async () => {
    const short = await estimateVariant('Qwen/Qwen3-8B-GGUF', 'Q4_K_M', 4096);
    const long = await estimateVariant('Qwen/Qwen3-8B-GGUF', 'Q4_K_M', 32768);
    expect(long.kvCacheBytes).toBe(short.kvCacheBytes * 8);
    expect(long.totalBytes).toBeGreaterThan(short.totalBytes);
  });

  it('quick ratings are approximate and recommendations are sectioned', async () => {
    const page = await searchModels({ query: 'Qwen3-4B' });
    const quick = await quickRating(page.items[0]);
    expect(quick.estimate?.isApproximate).toBe(true);
    const sections = await getRecommendations();
    expect(sections.map((s) => s.id)).toContain('bestForThisMac');
    expect(sections.every((s) => s.items.length > 0 && s.items.length <= 6)).toBe(true);
  });

  it('unknown repositories fail with a NotFound AppError', async () => {
    await expect(getModelDetails('nope/nope')).rejects.toMatchObject({ code: 'NotFound' });
  });
});
