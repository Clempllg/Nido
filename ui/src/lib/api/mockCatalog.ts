/**
 * Browser-only Hugging Face catalog used by the mock backend. It mirrors the shapes of the
 * real commands (and the same estimate formulas as `nido-core`) so the Marketplace can be
 * developed and tested without the app. Never used inside Tauri.
 */
import type { Estimate } from './types/Estimate';
import type { ModelDetails } from './types/ModelDetails';
import type { ModelSummary } from './types/ModelSummary';
import type { Page } from './types/Page';
import type { QuantVariant } from './types/QuantVariant';
import type { QuickRating } from './types/QuickRating';
import type { Rating } from './types/Rating';
import type { RecommendationSection } from './types/RecommendationSection';
import type { SearchQuery } from './types/SearchQuery';
import type { VariantEstimate } from './types/VariantEstimate';

const GIB = 1024 ** 3;
const BUDGET = 13.5 * GIB;
const BANDWIDTH_GBPS = 150;
const PAGE_SIZE = 6;
const OFFLINE_KEY = 'nido.mock.offline';

interface Seed {
  repoId: string;
  paramsB: number;
  downloads: number;
  likes: number;
  updated: string;
  pipeline: string;
  gated?: boolean;
  license: string;
  /** (layers, kv heads, head dim) used for the KV cache. */
  kv: [number, number, number];
}

const SEEDS: Seed[] = [
  {
    repoId: 'Qwen/Qwen3-8B-GGUF',
    paramsB: 8.2,
    downloads: 1_042_429,
    likes: 447,
    updated: '2025-05-21',
    pipeline: 'text-generation',
    license: 'apache-2.0',
    kv: [36, 8, 128]
  },
  {
    repoId: 'Qwen/Qwen3-4B-GGUF',
    paramsB: 4,
    downloads: 1_208_198,
    likes: 310,
    updated: '2025-05-21',
    pipeline: 'text-generation',
    license: 'apache-2.0',
    kv: [36, 8, 128]
  },
  {
    repoId: 'Qwen/Qwen2.5-Coder-14B-Instruct-GGUF',
    paramsB: 14.8,
    downloads: 161_550,
    likes: 98,
    updated: '2024-11-12',
    pipeline: 'text-generation',
    license: 'apache-2.0',
    kv: [48, 8, 128]
  },
  {
    repoId: 'Qwen/Qwen2.5-0.5B-Instruct-GGUF',
    paramsB: 0.5,
    downloads: 841_958,
    likes: 174,
    updated: '2024-09-20',
    pipeline: 'text-generation',
    license: 'apache-2.0',
    kv: [24, 2, 64]
  },
  {
    repoId: 'unsloth/Qwen3.8-27B-GGUF',
    paramsB: 27.3,
    downloads: 9_407_256,
    likes: 6243,
    updated: '2026-08-13',
    pipeline: 'image-text-to-text',
    license: 'apache-2.0',
    kv: [64, 8, 128]
  },
  {
    repoId: 'unsloth/gemma-4-12b-it-GGUF',
    paramsB: 11.9,
    downloads: 2_256_923,
    likes: 880,
    updated: '2026-07-17',
    pipeline: 'image-text-to-text',
    license: 'apache-2.0',
    kv: [48, 8, 128]
  },
  {
    repoId: 'ggml-org/gpt-oss-20b-GGUF',
    paramsB: 20.9,
    downloads: 680_982,
    likes: 512,
    updated: '2026-11-12',
    pipeline: 'text-generation',
    license: 'apache-2.0',
    kv: [24, 8, 64]
  },
  {
    repoId: 'bartowski/Llama-3.3-70B-Instruct-GGUF',
    paramsB: 70.5,
    downloads: 169_238,
    likes: 301,
    updated: '2025-01-20',
    pipeline: 'text-generation',
    license: 'llama3.3',
    kv: [80, 8, 128]
  },
  {
    repoId: 'google/gemma-3-4b-it-qat-q4_0-gguf',
    paramsB: 3.9,
    downloads: 1306,
    likes: 353,
    updated: '2025-04-11',
    pipeline: 'image-text-to-text',
    gated: true,
    license: 'gemma',
    kv: [34, 4, 256]
  },
  {
    repoId: 'bartowski/Llama-3.2-3B-Instruct-GGUF',
    paramsB: 3.2,
    downloads: 197_836,
    likes: 120,
    updated: '2024-09-26',
    pipeline: 'text-generation',
    license: 'llama3.2',
    kv: [28, 8, 128]
  },
  {
    repoId: 'openbmb/MiniCPM5-2B-GGUF',
    paramsB: 2.5,
    downloads: 791_649,
    likes: 64,
    updated: '2026-11-11',
    pipeline: 'text-generation',
    license: 'apache-2.0',
    kv: [40, 2, 64]
  },
  {
    repoId: 'unsloth/DeepSeek-R1-Distill-Qwen-14B-GGUF',
    paramsB: 14.8,
    downloads: 194_536,
    likes: 210,
    updated: '2025-02-01',
    pipeline: 'text-generation',
    license: 'apache-2.0',
    kv: [48, 8, 128]
  }
];

const QUANTS: [string, number, number][] = [
  // [name, bits per weight, quality rank]
  ['F16', 16, 11],
  ['Q8_0', 8.5, 10],
  ['Q6_K', 6.6, 9],
  ['Q5_K_M', 5.7, 8],
  ['Q4_K_M', 4.9, 6],
  ['Q3_K_M', 3.9, 3],
  ['Q2_K', 3.0, 0]
];

function nameOf(repoId: string): string {
  return repoId.split('/')[1] ?? repoId;
}

function summaryOf(s: Seed): ModelSummary {
  const [author, name] = s.repoId.split('/');
  const label = `${s.paramsB < 1 ? s.paramsB.toFixed(1) : Math.round(s.paramsB)}B`;
  return {
    repoId: s.repoId,
    author: author ?? '',
    name: name ?? s.repoId,
    downloads: s.downloads,
    likes: s.likes,
    lastModified: `${s.updated}T00:00:00.000Z`,
    tags: ['gguf', s.pipeline, `license:${s.license}`],
    pipelineTag: s.pipeline,
    gated: s.gated ?? false,
    sizeLabel: label,
    sizeBillions: s.paramsB
  };
}

function variantsOf(s: Seed): QuantVariant[] {
  return QUANTS.map(([quant, bpw]) => {
    const size = Math.round((s.paramsB * 1e9 * bpw) / 8);
    return {
      quant,
      totalSize: size,
      files: [
        {
          path: `${nameOf(s.repoId).replace(/-GGUF$/i, '')}-${quant}.gguf`,
          size,
          sha256: null,
          split: null
        }
      ]
    };
  }).filter((v) => v.totalSize > 0);
}

function rate(total: number, tps: number | null): Rating {
  if (total > BUDGET) return 'wontFit';
  const ratio = total / BUDGET;
  if (ratio <= 0.7 && (tps === null || tps >= 20)) return 'good';
  if (ratio <= 0.9 && (tps === null || tps >= 8)) return 'fair';
  return 'poor';
}

function estimateOf(s: Seed, weights: number, context: number, approximate: boolean): Estimate {
  const [layers, kvHeads, headDim] = s.kv;
  const ctx = Math.min(context, 131_072);
  const kv = layers * kvHeads * ctx * headDim * 2 * 2;
  const overhead = GIB + Math.round(weights / 20);
  const total = weights + kv + overhead;
  const tps = (BANDWIDTH_GBPS * 1e9 * 0.65) / weights;
  return {
    weightsBytes: weights,
    kvCacheBytes: kv,
    overheadBytes: overhead,
    totalBytes: total,
    budgetBytes: BUDGET,
    memoryRatio: total / BUDGET,
    tokensPerSecond: tps,
    rating: rate(total, tps),

    gpuLayers: null,
    isApproximate: approximate,
    contextLength: ctx
  };
}

function find(repoId: string): Seed {
  const seed = SEEDS.find((s) => s.repoId === repoId);
  if (!seed) throw { code: 'NotFound', message: 'Model not found', details: repoId };
  return seed;
}

function isOffline(): boolean {
  try {
    return globalThis.localStorage?.getItem(OFFLINE_KEY) === '1';
  } catch {
    return false;
  }
}

function estimatesOf(seed: Seed, context: number, approximate = false): VariantEstimate[] {
  const all = variantsOf(seed).map((v) => ({
    quant: v.quant,
    estimate: estimateOf(seed, v.totalSize, context, approximate),
    recommended: false
  }));
  const rank = new Map(QUANTS.map(([q, , r]) => [q, r]));
  const pick = (rating: Rating) =>
    all
      .filter((v) => v.estimate.rating === rating && (rank.get(v.quant) ?? 0) > 0)
      .sort((a, b) => (rank.get(b.quant) ?? 0) - (rank.get(a.quant) ?? 0))[0];
  const best = pick('good') ?? pick('fair');
  if (best) best.recommended = true;
  return all;
}

const MOCK_MLX_MODELS: ModelSummary[] = [
  {
    repoId: 'prism-ml/Ternary-Bonsai-27B-mlx-2bit',
    author: 'prism-ml',
    name: 'Ternary-Bonsai-27B-mlx-2bit',
    downloads: 902447,
    likes: 0,
    lastModified: '',
    tags: ['mlx', 'safetensors', 'text-generation'],
    pipelineTag: 'text-generation',
    gated: false,
    sizeLabel: '27B',
    sizeBillions: 27
  }
];

export function mockSearch(query: Partial<SearchQuery>): Page<ModelSummary> {
  const q = (query.query ?? '').trim().toLowerCase();
  const models = query.format === 'mlx' ? MOCK_MLX_MODELS : SEEDS.map(summaryOf);
  const items = models.filter(
    (model) =>
      model.repoId.toLowerCase().includes(q) && (!query.task || model.pipelineTag === query.task)
  );
  const sort = query.sort ?? 'downloads';
  items.sort((a, b) =>
    sort === 'updated' ? b.lastModified.localeCompare(a.lastModified) : b.downloads - a.downloads
  );
  const offset = Number(query.cursor ?? 0) || 0;
  const limit = query.limit ?? PAGE_SIZE;
  return {
    items: items.slice(offset, offset + limit),
    nextCursor: offset + limit < items.length ? String(offset + limit) : null,
    stale: isOffline()
  };
}

export function mockDetails(repoId: string): ModelDetails {
  const seed = find(repoId);
  return {
    summary: summaryOf(seed),
    readmeMarkdown: `# ${nameOf(repoId)}\n\nQuantized GGUF builds of **${nameOf(repoId)}**.\n\n- Runs with llama.cpp\n- See the [model card](https://huggingface.co/${repoId}) for details.\n\n\`\`\`\nllama-server -m model.gguf\n\`\`\`\n`,
    license: seed.license,
    variants: variantsOf(seed),
    baseModel: null,
    parameterCount: Math.round(seed.paramsB * 1e9),
    architecture: 'llama',
    contextLength: 131_072,
    stale: isOffline()
  };
}

export function mockEstimateVariants(repoId: string, context = 8192): VariantEstimate[] {
  return estimatesOf(find(repoId), context);
}

export function mockEstimateVariant(repoId: string, quant: string, context = 8192): Estimate {
  const found = mockEstimateVariants(repoId, context).find((v) => v.quant === quant);
  if (!found) throw { code: 'NotFound', message: 'Variant not found', details: quant };
  return found.estimate;
}

export function mockQuickRating(repoId: string): QuickRating {
  const all = estimatesOf(find(repoId), 8192, true);
  const best = all.find((v) => v.recommended) ?? all[all.length - 1];
  return {
    repoId,
    quant: best?.quant ?? null,
    estimate: best?.estimate ?? null,
    noVariants: !best
  };
}

export function mockRecommendations(): RecommendationSection[] {
  const rated = SEEDS.filter((s) => !s.gated).flatMap((s) => {
    const best = estimatesOf(s, 8192, true).find((v) => v.recommended);
    return best
      ? [{ seed: s, model: { summary: summaryOf(s), quant: best.quant, estimate: best.estimate } }]
      : [];
  });
  const stale = isOffline();
  const by = (f: (r: (typeof rated)[number]) => boolean, order: (a: number, b: number) => number) =>
    rated
      .filter(f)
      .sort((a, b) => order(a.seed.paramsB, b.seed.paramsB))
      .slice(0, 6)
      .map((r) => r.model);
  return [
    { id: 'bestForThisMac', items: rated.slice(0, 6).map((r) => r.model), stale },
    {
      id: 'fastAndLight',
      items: by(
        (r) => r.seed.paramsB <= 4.5,
        (a, b) => a - b
      ),
      stale
    },
    {
      id: 'coding',
      items: by(
        (r) => /coder/i.test(r.seed.repoId),
        (a, b) => b - a
      ),
      stale
    },
    {
      id: 'mostCapable',
      items: by(
        () => true,
        (a, b) => b - a
      ),
      stale
    }
  ].filter((s) => s.items.length > 0) as RecommendationSection[];
}
