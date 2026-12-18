/**
 * Browser-only stand-in for external providers and model import (see `mock.ts`). Providers are
 * kept in localStorage; an API key is never remembered, only the fact that one was given.
 */
import { mockListInstalled, mockRegisterImported } from './mockDownloads';
import type { ConnectionTest } from './types/ConnectionTest';
import type { DetectedProvider } from './types/DetectedProvider';
import type { ImportCandidate } from './types/ImportCandidate';
import type { ImportResult } from './types/ImportResult';
import type { ImportScan } from './types/ImportScan';
import type { InstalledModel } from './types/InstalledModel';
import type { NewProvider } from './types/NewProvider';
import type { ProviderConfig } from './types/ProviderConfig';
import type { ProviderKind } from './types/ProviderKind';
import type { ProviderModel } from './types/ProviderModel';
import type { ProviderPatch } from './types/ProviderPatch';
import type { Quant } from './types/Quant';

const STORAGE_KEY = 'nido.mock.providers';
const GIB = 1024 ** 3;
const TESTING = import.meta.env.MODE === 'test';

const DEFAULT_URL: Record<ProviderKind, string> = {
  ollama: 'http://127.0.0.1:11434',
  'openai-compatible': 'http://127.0.0.1:1234'
};
const DEFAULT_NAME: Record<ProviderKind, string> = {
  ollama: 'Ollama',
  'openai-compatible': 'OpenAI-compatible server'
};

const OLLAMA_MODELS: ProviderModel[] = [
  model('llama3.2:3b', 2.0 * GIB, '3.2B', 'Q4_K_M', 'llama'),
  model('qwen3:8b', 5.2 * GIB, '8.2B', 'Q4_K_M', 'qwen3'),
  model('gemma3:4b', 3.3 * GIB, '4.3B', 'Q4_K_M', 'gemma3')
];
const LMSTUDIO_MODELS: ProviderModel[] = [
  model('qwen2.5-7b-instruct', null, null, null, null),
  model('mistral-7b-instruct-v0.3', null, null, null, null)
];

function model(
  id: string,
  size: number | null,
  parameterSize: string | null,
  quantization: string | null,
  family: string | null
): ProviderModel {
  return {
    id,
    displayName: id,
    sizeBytes: size === null ? null : Math.round(size),
    parameterSize,
    quantization,
    family
  };
}

function appError(code: string, message: string) {
  return { code, message, details: null };
}

let memory: ProviderConfig[] | null = null;

function read(): ProviderConfig[] {
  if (memory) return memory;
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY);
    if (raw) memory = JSON.parse(raw) as ProviderConfig[];
  } catch {
    /* start empty */
  }
  memory ??= [];
  return memory;
}

function write() {
  try {
    globalThis.localStorage?.setItem(STORAGE_KEY, JSON.stringify(read()));
  } catch {
    /* kept in memory */
  }
}

/** Test hook: forget every provider and scanned model. */
export function resetMockProviders() {
  memory = [];
  globalThis.localStorage?.removeItem(STORAGE_KEY);
  imported.clear();
}

export function normalizeUrl(input: string): string {
  let text = input.trim();
  if (!text) throw appError('InvalidInput', 'Invalid provider address');
  if (!text.includes('://')) text = `http://${text}`;
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    throw appError('InvalidInput', 'Invalid provider address');
  }
  if (url.protocol !== 'http:' && url.protocol !== 'https:')
    throw appError('InvalidInput', 'Invalid provider address');
  const path = url.pathname.replace(/\/+$/, '').replace(/\/v1$/, '');
  return `${url.origin}${path}`;
}

function isLoopback(url: string): boolean {
  const host = new URL(url).hostname;
  return host === 'localhost' || host === '127.0.0.1' || host === '[::1]';
}

/** Which servers "exist" in the preview: the two default ports and anything on a LAN address. */
function reachable(kind: ProviderKind, url: string): boolean {
  if (url === DEFAULT_URL[kind]) return true;
  const host = new URL(url).hostname;
  return host.startsWith('192.168.') || host.endsWith('.lan');
}

function modelsFor(kind: ProviderKind): ProviderModel[] {
  return kind === 'ollama' ? OLLAMA_MODELS : LMSTUDIO_MODELS;
}

function must(id: string): ProviderConfig {
  const p = read().find((p) => p.id === id);
  if (!p) throw appError('NotFound', 'Provider not found');
  return p;
}

export function mockListProviders(): ProviderConfig[] {
  return structuredClone(read());
}

export function mockAddProvider(input: NewProvider): ProviderConfig {
  const baseUrl = normalizeUrl(input.baseUrl ?? DEFAULT_URL[input.kind]);
  const name = input.name?.trim() || DEFAULT_NAME[input.kind];
  if (name.length > 60) throw appError('InvalidInput', 'Provider name too long');
  const provider: ProviderConfig = {
    id: `prov-${Date.now().toString(36)}-${read().length}`,
    kind: input.kind,
    name,
    baseUrl,
    enabled: input.enabled ?? true,
    hasApiKey: !!input.apiKey?.trim(),
    isLoopback: isLoopback(baseUrl),
    status: 'unknown',
    lastError: null,
    lastCheckedAt: null
  };
  read().push(provider);
  write();
  return structuredClone(provider);
}

export function mockUpdateProvider(id: string, patch: ProviderPatch): ProviderConfig {
  const p = must(id);
  if (patch.name != null) p.name = patch.name.trim() || DEFAULT_NAME[p.kind];
  if (patch.baseUrl != null) {
    const url = normalizeUrl(patch.baseUrl);
    if (url !== p.baseUrl) {
      p.baseUrl = url;
      p.isLoopback = isLoopback(url);
      p.status = 'unknown';
      p.lastError = null;
      p.lastCheckedAt = null;
    }
  }
  if (patch.enabled != null) p.enabled = patch.enabled;
  if (patch.apiKey?.trim()) p.hasApiKey = true;
  else if (patch.clearApiKey) p.hasApiKey = false;
  write();
  return structuredClone(p);
}

export function mockRemoveProvider(id: string) {
  must(id);
  memory = read().filter((p) => p.id !== id);
  write();
}

function probe(kind: ProviderKind, url: string): ConnectionTest {
  const normalized = normalizeUrl(url);
  if (!reachable(kind, normalized)) {
    return {
      status: 'unreachable',
      version: null,
      modelCount: null,
      latencyMs: 5,
      message: `cannot reach the provider: connection refused (${normalized})`
    };
  }
  return {
    status: 'connected',
    version: kind === 'ollama' ? '0.40.22' : null,
    modelCount: modelsFor(kind).length,
    latencyMs: 12,
    message: null
  };
}

export function mockTestProvider(id: string): ConnectionTest {
  const p = must(id);
  const result = probe(p.kind, p.baseUrl);
  p.status = result.status;
  p.lastError = result.message;
  p.lastCheckedAt = Date.now();
  write();
  return result;
}

export function mockTestDraft(kind: ProviderKind, baseUrl: string): ConnectionTest {
  return probe(kind, baseUrl);
}

export function mockProviderModels(id: string): ProviderModel[] {
  const p = must(id);
  if (!p.enabled) throw appError('InvalidInput', 'The provider is disabled');
  if (!reachable(p.kind, p.baseUrl)) {
    p.status = 'unreachable';
    write();
    throw appError('ProviderUnreachable', 'The provider is unreachable');
  }
  p.status = 'connected';
  write();
  return structuredClone(modelsFor(p.kind));
}

export function mockDetectProviders(): DetectedProvider[] {
  const added = (kind: ProviderKind) =>
    read().some((p) => p.kind === kind && p.baseUrl === DEFAULT_URL[kind]);
  return [
    {
      kind: 'ollama',
      name: 'Ollama',
      baseUrl: DEFAULT_URL.ollama,
      status: 'connected',
      version: '0.40.22',
      modelCount: OLLAMA_MODELS.length,
      alreadyAdded: added('ollama')
    },
    {
      kind: 'openai-compatible',
      name: 'LM Studio',
      baseUrl: DEFAULT_URL['openai-compatible'],
      status: TESTING ? 'unreachable' : 'unreachable',
      version: null,
      modelCount: null,
      alreadyAdded: added('openai-compatible')
    }
  ];
}

// ---------- Import of existing GGUF files ----------

const imported = new Map<string, ImportCandidate>();

function candidate(
  key: string,
  source: ImportCandidate['source'],
  displayName: string,
  repoId: string,
  quant: string,
  gib: number,
  sizeLabel: string,
  rating: ImportCandidate['rating']
): ImportCandidate {
  return {
    key,
    source,
    displayName,
    repoId,
    quant: quant as Quant,
    partCount: 1,
    totalBytes: Math.round(gib * GIB),
    architecture: 'llama',
    sizeLabel,
    contextLength: 131072,
    rating,
    alreadyImported: false
  };
}

export function mockScanImportable(customDir: string | null): ImportScan {
  const found: ImportCandidate[] = [
    candidate(
      '/Users/you/.ollama/models/blobs/sha256-aaa',
      'ollama',
      'llama3.2:3b',
      'ollama/llama3.2:3b',
      'Q4_K_M',
      2,
      '3B',
      'good'
    ),
    candidate(
      '/Users/you/.ollama/models/blobs/sha256-bbb',
      'ollama',
      'qwen3:14b',
      'ollama/qwen3:14b',
      'Q4_K_M',
      9,
      '14B',
      'fair'
    ),
    candidate(
      '/Users/you/.lmstudio/models/lmstudio-community/Mistral-7B-GGUF/Mistral-7B-Q5_K_M.gguf',
      'lmstudio',
      'Mistral-7B-GGUF',
      'lmstudio-community/Mistral-7B-GGUF',
      'Q5_K_M',
      5.1,
      '7B',
      'good'
    ),
    candidate(
      '/Users/you/.cache/huggingface/hub/models--unsloth--Qwen3-32B-GGUF/snapshots/1/Qwen3-32B-Q8_0.gguf',
      'hf-cache',
      'Qwen3-32B-GGUF',
      'unsloth/Qwen3-32B-GGUF',
      'Q8_0',
      34,
      '32B',
      'wontFit'
    )
  ];
  if (customDir) {
    found.push(
      candidate(
        `${customDir}/gemma-3-4b-it-Q4_K_M.gguf`,
        'custom',
        'gemma-3-4b-it',
        'local/gemma-3-4b-it',
        'Q4_K_M',
        2.5,
        '4B',
        'good'
      )
    );
  }
  const installed = new Set(mockListInstalled().map((m) => m.id));
  imported.clear();
  for (const c of found) {
    imported.set(c.key, c);
    c.alreadyImported = installed.has(importedId(c));
  }
  return { candidates: structuredClone(found), skipped: customDir ? 1 : 0 };
}

function importedId(c: ImportCandidate): string {
  return `${c.source}:${c.repoId}:${c.quant}`;
}

export function mockImportModels(keys: string[]): ImportResult {
  const out: string[] = [];
  for (const key of keys) {
    const c = imported.get(key);
    if (!c) throw appError('InvalidInput', 'Scan again before importing');
    const model: InstalledModel = {
      id: importedId(c),
      repoId: c.repoId,
      quant: c.quant,
      displayName: c.displayName,
      files: [{ path: c.key, size: c.totalBytes, sha256: null }],
      totalBytes: c.totalBytes,
      architecture: c.architecture,
      sizeLabel: c.sizeLabel,
      contextLength: c.contextLength,
      available: true,
      installedAt: Date.now(),
      lastUsedAt: null,
      rating: c.rating,
      supportsThinking: false,
      source: c.source
    };
    mockRegisterImported(model);
    c.alreadyImported = true;
    out.push(model.id);
  }
  return { imported: out };
}

/** Name of a provider model for the mock chat (used by `mockChat`). */
export function mockProviderExists(id: string): boolean {
  return read().some((p) => p.id === id);
}
export function mockProviderName(id: string): string {
  return read().find((p) => p.id === id)?.name ?? id;
}
