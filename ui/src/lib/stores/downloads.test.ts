import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import * as api from '#lib/api';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { downloads } from './downloads.svelte';
import { models } from './models.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

const REPO = 'Qwen/Qwen2.5-0.5B-Instruct-GGUF';

async function until(check: () => boolean, ms = 20_000) {
  const end = Date.now() + ms;
  while (!check()) {
    if (Date.now() > end) throw new Error('timed out');
    await vi.advanceTimersByTimeAsync(100);
  }
}

beforeEach(async () => {
  vi.useFakeTimers();
  localStorage.clear();
  resetMockDownloads();
  downloads.reset();
  models.items = [];
  ui.toasts = [];
  await settings.update(structuredClone(api.defaultSettings));
  await downloads.init();
});

afterEach(() => {
  vi.useRealTimers();
});

describe('downloads store', () => {
  it('downloads, verifies and installs a model', async () => {
    const id = await downloads.start(REPO, 'Q4_K_M');
    expect(id).toBeTruthy();
    await until(() => downloads.list[0]?.state.kind === 'downloading');
    expect(downloads.activeCount).toBe(1);
    await until(() => downloads.list[0]?.state.kind === 'completed');
    expect(downloads.activeCount).toBe(0);
    await vi.advanceTimersByTimeAsync(10);
    expect(models.isInstalled(REPO, 'Q4_K_M')).toBe(true);
    expect(models.hasRepo(REPO)).toBe(true);
    expect(ui.toasts.some((t) => t.kind === 'success')).toBe(true);
  });

  it('pauses and resumes without losing progress', async () => {
    const id = (await downloads.start(REPO, 'Q4_K_M'))!;
    await until(() => {
      const s = downloads.jobs[id]?.state;
      return s?.kind === 'downloading' && s.downloaded > 0;
    });
    await downloads.pause(id);
    const paused = downloads.jobs[id].state;
    expect(paused.kind).toBe('paused');
    const kept = paused.kind === 'paused' ? paused.downloaded : 0;
    await vi.advanceTimersByTimeAsync(1000);
    expect(downloads.jobs[id].state).toEqual(paused);
    await downloads.resume(id);
    const s = downloads.jobs[id].state;
    expect(s.kind === 'downloading' && s.downloaded).toBe(kept);
  });

  it('removes a cancelled job', async () => {
    const id = (await downloads.start(REPO, 'Q4_K_M'))!;
    await downloads.cancel(id);
    expect(downloads.jobs[id]).toBeUndefined();
    expect(downloads.activeCount).toBe(0);
  });

  it('queues beyond the concurrency limit', async () => {
    await downloads.start(REPO, 'Q4_K_M');
    await downloads.start(REPO, 'Q8_0');
    await vi.advanceTimersByTimeAsync(200);
    const kinds = downloads.list.map((j) => j.state.kind);
    expect(kinds).toEqual(['downloading', 'queued']);
    expect(downloads.activeCount).toBe(2);
  });

  it('refuses a gated repository without a token and accepts it with one', async () => {
    const page = await api.searchModels({ query: '' });
    const gated = page.items.find((m) => m.gated);
    if (!gated) return;
    expect(await downloads.start(gated.repoId, 'Q4_K_M')).toBeNull();
    expect(ui.toasts.some((t) => t.kind === 'error')).toBe(true);
    expect(await downloads.saveToken('hf_x')).toBe(true);
    expect(downloads.hasToken).toBe(true);
    expect(localStorage.getItem('nido.mock.hasToken')).toBe('1');
    expect(JSON.stringify(localStorage)).not.toContain('hf_x');
    await downloads.saveToken(null);
    expect(downloads.hasToken).toBe(false);
  });

  it('deletes installed models', async () => {
    await downloads.start(REPO, 'Q4_K_M');
    await until(() => downloads.list[0]?.state.kind === 'completed');
    await vi.advanceTimersByTimeAsync(10);
    await models.remove(`${REPO}:Q4_K_M`);
    expect(models.items).toHaveLength(0);
  });
});
