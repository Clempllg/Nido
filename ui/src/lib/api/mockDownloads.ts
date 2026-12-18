/**
 * Browser-only download engine used by the mock backend: simulated transfers with progress
 * events, pause/resume/cancel, an "installed models" list kept in localStorage and a fake
 * Keychain flag (the token itself is never stored). Never used inside Tauri.
 */
import { mockDetails, mockEstimateVariant, mockEstimateVariants } from './mockCatalog';
import type { InstalledEstimate } from './types/InstalledEstimate';
import type { DiskUsage } from './types/DiskUsage';
import type { DownloadEvent } from './types/DownloadEvent';
import type { DownloadJob } from './types/DownloadJob';
import type { DownloadState } from './types/DownloadState';
import type { InstalledModel } from './types/InstalledModel';
import type { Quant } from './types/Quant';

const GIB = 1024 ** 3;
const INSTALLED_KEY = 'nido.mock.installed';
const TOKEN_KEY = 'nido.mock.hasToken';
const TICK_MS = 100;
/** A simulated download lasts about this long, whatever its size. */
const TRANSFER_MS = 8000;
const VERIFY_MS = 600;
const DEFAULT_DIR = '/Users/you/Library/Application Support/Nido/models';

type Handler = (event: DownloadEvent) => void;

const handlers = new Set<Handler>();

export const mockDownloadEvents = {
  subscribe(handler: Handler): () => void {
    handlers.add(handler);
    return () => handlers.delete(handler);
  }
};

function emit(event: DownloadEvent) {
  for (const handler of handlers) handler(structuredClone(event));
}

const jobs = new Map<string, DownloadJob>();
/** Bytes kept when a job was paused, to continue from there. */
const kept = new Map<string, number>();
let nextId = 1;
let timer: ReturnType<typeof setInterval> | null = null;
let settings = { concurrent: 1, directory: DEFAULT_DIR };

/** Applies the relevant settings (called by the mock backend before each command). */
export function configureMockDownloads(next: { concurrent: number; directory: string }) {
  const changed = next.concurrent !== settings.concurrent;
  settings = { concurrent: next.concurrent, directory: next.directory || DEFAULT_DIR };
  if (changed) schedule();
}

/** Test hook: forget every job and installed model. */
export function resetMockDownloads() {
  if (timer) clearInterval(timer);
  timer = null;
  jobs.clear();
  kept.clear();
  nextId = 1;
  globalThis.localStorage?.removeItem(INSTALLED_KEY);
  globalThis.localStorage?.removeItem(TOKEN_KEY);
}

function setState(job: DownloadJob, state: DownloadState) {
  job.state = state;
  emit({ kind: 'updated', job });
}

function total(job: DownloadJob): number {
  return job.files.reduce((sum, f) => sum + f.size, 0);
}

function readInstalled(): InstalledModel[] {
  try {
    return JSON.parse(globalThis.localStorage?.getItem(INSTALLED_KEY) ?? '[]') as InstalledModel[];
  } catch {
    return [];
  }
}

function writeInstalled(models: InstalledModel[]) {
  globalThis.localStorage?.setItem(INSTALLED_KEY, JSON.stringify(models));
}

function running(): DownloadJob[] {
  return [...jobs.values()].filter(
    (j) => j.state.kind === 'downloading' || j.state.kind === 'verifying'
  );
}

function schedule() {
  const queued = [...jobs.values()].filter((j) => j.state.kind === 'queued');
  let free = settings.concurrent - running().length;
  for (const job of queued) {
    if (free-- <= 0) break;
    setState(job, {
      kind: 'downloading',
      downloaded: kept.get(job.id) ?? 0,
      total: total(job),
      bytesPerSecond: 0
    });
  }
  if (!timer && [...jobs.values()].some((j) => j.state.kind === 'downloading')) {
    timer = setInterval(tick, TICK_MS);
  }
  if (timer && !running().length) {
    clearInterval(timer);
    timer = null;
  }
}

function tick() {
  for (const job of jobs.values()) {
    if (job.state.kind !== 'downloading') continue;
    const size = total(job);
    const step = (size / TRANSFER_MS) * TICK_MS;
    const downloaded = Math.min(size, job.state.downloaded + step);
    if (downloaded >= size) {
      setState(job, { kind: 'verifying' });
      setTimeout(() => finish(job), VERIFY_MS);
    } else {
      setState(job, {
        kind: 'downloading',
        downloaded: Math.round(downloaded),
        total: size,
        bytesPerSecond: (step * 1000) / TICK_MS
      });
    }
  }
}

function finish(job: DownloadJob) {
  if (!jobs.has(job.id) || job.state.kind !== 'verifying') return;
  const dir = `${settings.directory}/${job.repoId}`;
  const details = mockDetails(job.repoId);
  const rating =
    mockEstimateVariants(job.repoId).find((v) => v.quant === job.quant)?.estimate.rating ?? null;
  const id = `${job.repoId}:${job.quant}`;
  const model: InstalledModel = {
    id,
    repoId: job.repoId,
    quant: job.quant,
    displayName: (job.repoId.split('/')[1] ?? job.repoId).replace(/-GGUF$/i, ''),
    files: job.files.map((f) => ({ path: `${dir}/${f.path}`, size: f.size, sha256: f.sha256 })),
    totalBytes: total(job),
    architecture: details.architecture ?? 'llama',
    sizeLabel: details.summary.sizeLabel,
    contextLength: details.contextLength,
    available: true,
    installedAt: Date.now(),
    lastUsedAt: null,
    rating,
    // Qwen3-style templates have a thinking switch.
    supportsThinking: /qwen3|deepseek-r1/i.test(job.repoId),
    source: 'nido'
  };
  writeInstalled([model, ...readInstalled().filter((m) => m.id !== id)]);
  setState(job, { kind: 'completed' });
  schedule();
}

function appError(code: string, message: string) {
  return { code, message, details: null };
}

export function mockStartDownload(repoId: string, quant: Quant): string {
  const details = mockDetails(repoId);
  if (details.summary.gated && !mockHasToken()) {
    throw appError('HfGated', 'This repository requires access');
  }
  const variant = details.variants.find((v) => v.quant === quant);
  if (!variant) throw appError('NotFound', 'Variant not found');
  const existing = [...jobs.values()].find((j) => j.repoId === repoId && j.quant === quant);
  if (existing && existing.state.kind !== 'completed') {
    if (existing.state.kind === 'paused' || existing.state.kind === 'failed') {
      mockResume(existing.id);
    }
    return existing.id;
  }
  if (existing) jobs.delete(existing.id);
  const job: DownloadJob = {
    id: `mock-${nextId++}`,
    repoId,
    quant,
    files: variant.files,
    state: { kind: 'queued' },
    createdAt: Date.now()
  };
  jobs.set(job.id, job);
  emit({ kind: 'updated', job });
  schedule();
  return job.id;
}

function mustGet(id: string): DownloadJob {
  const job = jobs.get(id);
  if (!job) throw appError('NotFound', 'Download not found');
  return job;
}

export function mockPause(id: string) {
  const job = mustGet(id);
  const s = job.state;
  if (s.kind === 'downloading') {
    kept.set(id, s.downloaded);
    setState(job, { kind: 'paused', downloaded: s.downloaded, total: s.total });
  } else if (s.kind === 'queued') {
    setState(job, { kind: 'paused', downloaded: 0, total: total(job) });
  }
  schedule();
}

export function mockResume(id: string) {
  const job = mustGet(id);
  const s = job.state;
  if (s.kind !== 'paused' && s.kind !== 'failed') return;
  if (s.kind === 'failed') kept.delete(id);
  setState(job, { kind: 'queued' });
  schedule();
}

export function mockCancel(id: string) {
  mustGet(id);
  jobs.delete(id);
  kept.delete(id);
  emit({ kind: 'removed', id });
  schedule();
}

export function mockListDownloads(): DownloadJob[] {
  return [...jobs.values()].map((j) => structuredClone(j));
}

/** Registers a model imported in place (its files stay where they are). */
export function mockRegisterImported(model: InstalledModel) {
  writeInstalled([model, ...readInstalled().filter((m) => m.id !== model.id)]);
}

export function mockListInstalled(): InstalledModel[] {
  return readInstalled();
}

/** Live estimates of the installed models, with no network (the real command reads stored metadata). */
export function mockEstimateInstalled(contextLength?: number): InstalledEstimate[] {
  return readInstalled()
    .filter((m) => m.available)
    .flatMap((m) => {
      try {
        return [{ modelId: m.id, estimate: mockEstimateVariant(m.repoId, m.quant, contextLength) }];
      } catch {
        return [];
      }
    });
}

export function mockDeleteModel(id: string) {
  writeInstalled(readInstalled().filter((m) => m.id !== id));
}

export function mockDiskUsage(): DiskUsage {
  const modelsBytes = readInstalled().reduce((sum, m) => sum + m.totalBytes, 0);
  const incompleteBytes = [...jobs.values()].reduce(
    (sum, j) =>
      sum + (j.state.kind === 'paused' || j.state.kind === 'downloading' ? j.state.downloaded : 0),
    0
  );
  return {
    directory: settings.directory,
    modelsBytes,
    incompleteBytes,
    freeBytes: 212 * GIB - modelsBytes,
    totalBytes: 500 * GIB
  };
}

export function mockCleanup(): number {
  return 0;
}

export function mockHasToken(): boolean {
  return globalThis.localStorage?.getItem(TOKEN_KEY) === '1';
}

/** Only a flag is remembered: the mock never keeps the token. */
export function mockSetToken(token: string | null) {
  if (token && token.trim()) globalThis.localStorage?.setItem(TOKEN_KEY, '1');
  else globalThis.localStorage?.removeItem(TOKEN_KEY);
}
