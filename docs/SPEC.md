# Nido — Product & Technical Specification

> Status: Draft 1 · Platform: macOS on Apple Silicon · License: MIT OR Apache-2.0
>
> This document is the single source of truth for building Nido. It is written to be
> executed milestone by milestone (see §12). Items marked **Decision** are settled;
> items marked **Open question** must be confirmed with the maintainer before implementing.

---

## Table of contents

1. Product overview
2. Tech stack
3. Repository layout
4. Core library (`nido-core`)
5. Tauri layer (`src-tauri`)
6. Frontend (`ui`)
7. Data model (SQLite)
8. Settings schema
9. Error handling & logging
10. Security & privacy
11. Testing strategy
12. Milestones
13. Conventions
14. Open-source setup & release
15. Open questions

---

## 1. Product overview

**Nido** is an open-source macOS desktop app to discover, download, and chat with local
large language models (LLMs). Its signature feature: before you download a model, Nido
tells you how well it will run **on your Mac** (Good / Fair / Poor / Won't fit), and it
recommends the best models for your hardware.

### 1.1 Goals

- Detect the Mac's hardware (chip, memory, GPU, memory bandwidth) precisely.
- Browse Hugging Face GGUF models in a built-in **Marketplace**, with per-quantization
  memory and speed estimates and a **Recommended** section tailored to the machine.
- Download models reliably (resume, checksum verification, split files).
- Chat with installed models, ChatGPT/Claude style, with an easy **model switcher** and
  **model options** (presets, sampling, context length).
- Feel native, fluid, and modern: animations and transitions everywhere, with full
  respect for "Reduce motion".

### 1.2 Non-goals (v1)

- Intel Macs, Windows, Linux.
- Cloud model APIs (OpenAI, Anthropic, …).
- MLX runtime (planned post-1.0), vision/multimodal models (`mmproj`), tool calling, RAG,
  fine-tuning, multi-window, sync, telemetry of any kind.

### 1.3 The three spaces

| Space | Purpose |
|---|---|
| **Chats** | Create and continue conversations with installed models. |
| **Marketplace** | Recommended / Explore / Installed models, downloads. |
| **Settings** | Floating centered modal with its own sidebar of sections. |

---

## 2. Tech stack

| Layer | Choice | Notes |
|---|---|---|
| App shell | **Tauri 2** | macOS target `aarch64-apple-darwin` only. |
| Frontend | **SvelteKit + Svelte 5 (runes)**, `adapter-static` (SPA, `ssr = false`) | TypeScript strict. |
| UI primitives | **bits-ui** (headless, accessible) | Dialog, Popover, Tabs, Slider, Select, Tooltip, Switch. |
| Styling | **Tailwind CSS v4** with design tokens defined as CSS custom properties | See §6.2. |
| Icons | **@lucide/svelte** | |
| Markdown | **marked** + **DOMPurify** + **shiki** (lazy-loaded languages) | |
| Core | **Rust** (edition 2021, stable toolchain) in `nido-core` | No Tauri dependency. |
| Async | **tokio** | |
| HTTP | **reqwest** (rustls, stream) | |
| Serialization | **serde**, **serde_json** | |
| Errors | **thiserror** (core), **anyhow** only in CLI | |
| Logging | **tracing**, **tracing-subscriber**, **tracing-appender** | |
| System info | **sysinfo**, `sysctlbyname` (via `libc`), `system_profiler -json` | |
| Metal | **objc2-metal** | `recommendedMaxWorkingSetSize`. |
| Database | **rusqlite** (`bundled`) + **rusqlite_migration** | |
| Hashing | **sha2** | |
| Secrets | **keyring** | Hugging Face token in macOS Keychain. |
| TS types | **ts-rs** | Export Rust DTOs to `ui/src/lib/api/types/`. |
| Inference engine | **llama-server** (llama.cpp, Metal), bundled as Tauri sidecar | Pinned version, see §4.6. |
| Tauri plugins | `tauri-plugin-opener`, `tauri-plugin-autostart`, `tauri-plugin-dialog` | Minimal set. |
| Package manager | **pnpm** | |
| Tests | `cargo test`, **wiremock** (HTTP mocks), **vitest** + **@testing-library/svelte** | |

---

## 3. Repository layout

```
nido/
├── CLAUDE.md
├── README.md
├── CONTRIBUTING.md
├── CODE_OF_CONDUCT.md
├── CHANGELOG.md
├── LICENSE-MIT
├── LICENSE-APACHE
├── Cargo.toml                    # workspace
├── rust-toolchain.toml
├── llama.cpp.version             # pinned llama.cpp tag/commit
├── scripts/
│   └── build-llama-server.sh     # builds the sidecar from the pinned version
├── docs/
│   ├── SPEC.md                   # this file
│   └── chip-table.md             # sources for memory bandwidth values
├── crates/
│   ├── nido-core/
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── error.rs
│   │   │   ├── hardware/         # mod.rs, chip_table.rs, metal.rs, sysctl.rs, profiler.rs
│   │   │   ├── gguf/             # mod.rs, reader.rs, range_reader.rs, metadata.rs
│   │   │   ├── estimate/         # mod.rs, memory.rs, speed.rs, rating.rs, quant.rs
│   │   │   ├── catalog/          # mod.rs, hf_client.rs, models.rs, cache.rs, recommend.rs
│   │   │   ├── download/         # mod.rs, queue.rs, job.rs, verify.rs
│   │   │   ├── runtime/          # mod.rs, server.rs, state.rs, chat.rs, sse.rs
│   │   │   ├── storage/          # mod.rs, migrations.rs, chats.rs, models.rs, cache.rs
│   │   │   └── options.rs        # GenerationOptions, LoadOptions, presets
│   │   └── tests/
│   │       ├── fixtures/         # HF JSON responses, synthetic GGUF builders
│   │       └── *.rs
│   └── nido-cli/                 # developer CLI to exercise nido-core
│       └── src/main.rs
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── capabilities/default.json
│   ├── binaries/                 # llama-server-aarch64-apple-darwin (gitignored, built)
│   └── src/
│       ├── main.rs
│       ├── lib.rs
│       ├── state.rs              # AppState (core services behind Arc)
│       ├── menu.rs
│       └── commands/             # hardware.rs, catalog.rs, downloads.rs, models.rs,
│                                 # runtime.rs, chats.rs, settings.rs
└── ui/
    ├── package.json
    ├── svelte.config.js
    ├── vite.config.ts
    └── src/
        ├── app.html
        ├── app.css               # Tailwind + tokens import
        ├── lib/
        │   ├── api/              # typed invoke wrappers + generated types
        │   ├── components/
        │   │   ├── ui/           # Button, IconButton, Badge, Card, Slider, Switch, Select,
        │   │   │                 # SegmentedControl, Tooltip, Popover, Dialog, Toast, Skeleton,
        │   │   │                 # ProgressBar, ProgressRing, Gauge, EmptyState, Kbd
        │   │   ├── layout/       # AppShell, Sidebar, SidebarItem, TitlebarDragRegion
        │   │   ├── chat/         # ChatView, MessageList, Message, ReasoningBlock, Composer,
        │   │   │                 # ModelPicker, ModelOptions, SwitchDivider, JumpToLatest
        │   │   ├── marketplace/  # HardwareCard, ModelCard, ModelGrid, ModelDetailPanel,
        │   │   │                 # VariantTable, MemoryGauge, RatingBadge, FiltersBar,
        │   │   │                 # InstalledList, DownloadsPopover
        │   │   └── settings/     # SettingsModal, SettingsSidebar, sections/*.svelte
        │   ├── motion/           # tokens.ts, transitions.ts, reduced.svelte.ts, actions.ts
        │   ├── stores/           # *.svelte.ts (runes-based state)
        │   ├── i18n/             # en.json, t.ts
        │   ├── markdown/         # render.ts (marked + DOMPurify + shiki)
        │   └── utils/            # format.ts (bytes, speed, dates), keyboard.ts
        └── routes/
            ├── +layout.svelte    # AppShell, global modals, shortcuts, toasts
            ├── +layout.ts        # export const ssr = false; export const prerender = false;
            ├── +page.svelte      # redirects to a new chat
            ├── chat/[id]/+page.svelte
            └── marketplace/
                ├── +layout.svelte            # tabs + DownloadsPopover anchor
                ├── recommended/+page.svelte
                ├── explore/+page.svelte
                └── installed/+page.svelte
```

**Decision:** `nido-core` never depends on Tauri. `src-tauri` is a thin adapter that maps
commands to core services and converts errors. `nido-cli` exists to test core logic
without a UI.

---

## 4. Core library (`nido-core`)

### 4.1 `hardware` — hardware detection

```rust
pub struct HardwareProfile {
    pub machine_name: String,          // "MacBook Pro" (system_profiler SPHardwareDataType)
    pub model_identifier: String,      // "Mac15,7" (sysctl hw.model)
    pub chip_name: String,             // "Apple M3 Pro" (sysctl machdep.cpu.brand_string)
    pub chip: Option<AppleChip>,       // parsed family + tier, None if unknown
    pub cpu_performance_cores: u32,    // sysctl hw.perflevel0.physicalcpu
    pub cpu_efficiency_cores: u32,     // sysctl hw.perflevel1.physicalcpu
    pub gpu_cores: Option<u32>,        // system_profiler SPDisplaysDataType -json → sppci_cores
    pub total_memory_bytes: u64,       // sysctl hw.memsize
    pub gpu_working_set_bytes: u64,    // Metal recommendedMaxWorkingSetSize
    pub memory_bandwidth_gbps: Option<f64>, // from chip table, None if unknown
    pub macos_version: String,         // sysctl kern.osproductversion
}

pub struct AppleChip { pub generation: u8, pub tier: ChipTier } // M3 + Pro
pub enum ChipTier { Base, Pro, Max, Ultra }

pub struct MemorySnapshot {
    pub available_bytes: u64,          // sysinfo available memory, refreshed on demand
    pub used_bytes: u64,
}
```

- Detection runs once at startup on a blocking thread and is cached; `rescan()` refreshes it.
  `system_profiler` is slow (~0.5–1 s): never call it on the UI path.
- **Chip table** (`chip_table.rs`): maps (generation, tier, GPU core count) → memory
  bandwidth in GB/s. Bandwidth depends on the GPU/CPU bin for some chips (e.g. M3 Max,
  M4 Max), so look up by GPU core count when needed. Every value must cite its Apple source
  in `docs/chip-table.md`. Starting values to **verify** before merging:

  | Chip | GB/s | Chip | GB/s |
  |---|---|---|---|
  | M1 | 68 | M3 | 100 |
  | M1 Pro | 200 | M3 Pro | 150 |
  | M1 Max | 400 | M3 Max | 300 (lower bin) / 400 |
  | M1 Ultra | 800 | M3 Ultra | 819 |
  | M2 | 100 | M4 | 120 |
  | M2 Pro | 200 | M4 Pro | 273 |
  | M2 Max | 400 | M4 Max | 410 (lower bin) / 546 |
  | M2 Ultra | 800 | M5 | 153 |

  Unknown chips → `memory_bandwidth_gbps = None`; ratings then use memory only (§4.3).

- **Memory budget** used by estimates:
  - `usable_bytes = gpu_working_set_bytes` (Metal's recommended maximum).
  - At check time: `effective_budget = min(usable_bytes, snapshot.available_bytes + loaded_model_bytes)`
    where `loaded_model_bytes` is the memory of the model Nido currently has loaded
    (it would be unloaded before loading another).
  - Marketplace ratings use `usable_bytes` (stable, "how this Mac performs");
    the Model Picker uses `effective_budget` (live, "can I load it right now").

### 4.2 `gguf` — metadata reader

Parse GGUF headers from a local file **or** a remote URL using HTTP `Range` requests,
without downloading the whole file.

- Format: little-endian; magic `GGUF`; versions **2 and 3** supported (v1 rejected).
  Header: `version: u32`, `tensor_count: u64`, `kv_count: u64`, then KV pairs.
- Value types: `0 u8, 1 i8, 2 u16, 3 i16, 4 u32, 5 i32, 6 f32, 7 bool, 8 string
  (u64 len + UTF-8 bytes), 9 array (type u32 + len u64 + items), 10 u64, 11 i64, 12 f64`.
- `RangeReader` implements `Read` over HTTP: fetches 2 MiB chunks lazily, hard cap 32 MiB.
- **Early stop:** stop parsing once all required keys are collected (they appear before the
  large `tokenizer.*` arrays in practice). Large arrays are skipped without allocation.
- Required/used keys (`{arch}` = value of `general.architecture`):

```rust
pub struct GgufMetadata {
    pub architecture: String,              // general.architecture
    pub name: Option<String>,              // general.name
    pub size_label: Option<String>,        // general.size_label, e.g. "8B"
    pub file_type: Option<u32>,            // general.file_type
    pub context_length: Option<u32>,       // {arch}.context_length
    pub block_count: u32,                  // {arch}.block_count
    pub embedding_length: u32,             // {arch}.embedding_length
    pub head_count: u32,                   // {arch}.attention.head_count
    pub head_count_kv: u32,                // {arch}.attention.head_count_kv (default = head_count)
    pub key_length: Option<u32>,           // {arch}.attention.key_length
    pub value_length: Option<u32>,         // {arch}.attention.value_length
    pub sliding_window: Option<u32>,       // {arch}.attention.sliding_window (if present)
    pub has_chat_template: bool,           // tokenizer.chat_template present
}
```

- Split models (`*-00001-of-0000N.gguf`): metadata is read from part 1 only.
- Unknown architectures must still parse; missing required keys → `GgufError::MissingKey`.

### 4.3 `estimate` — memory, speed, rating

```rust
pub struct EstimateInput<'a> {
    pub metadata: &'a GgufMetadata,
    pub weights_bytes: u64,            // sum of all GGUF parts
    pub context_length: u32,           // default 8192, clamped to model max
    pub kv_cache_type: KvCacheType,    // F16 (2 bytes/elem) in v1
}

pub struct Estimate {
    pub weights_bytes: u64,
    pub kv_cache_bytes: u64,
    pub overhead_bytes: u64,
    pub total_bytes: u64,
    pub budget_bytes: u64,
    pub memory_ratio: f32,                 // total / budget
    pub tokens_per_second: Option<f32>,
    pub rating: Rating,
    pub is_approximate: bool,              // true when metadata was guessed (see §6.7)
}

pub enum Rating { Good, Fair, Poor, WontFit }
```

- **KV cache:**
  `head_dim_k = key_length.unwrap_or(embedding_length / head_count)`,
  `head_dim_v = value_length.unwrap_or(head_dim_k)`,
  `kv_bytes = block_count × head_count_kv × context_length × (head_dim_k + head_dim_v) × bytes_per_elem`.
  This is an approximation (sliding-window and hybrid architectures use less); document it.
- **Overhead:** `1 GiB + 5% of weights_bytes` (compute buffers, runtime). Constant in one place.
- **Speed:** `tokens_per_second = bandwidth_gbps × 1e9 / weights_bytes × EFFICIENCY`,
  with `EFFICIENCY = 0.65` (calibrate later against real measurements).
- **Rating:**
  1. `total_bytes > budget_bytes` → `WontFit`
  2. `memory_ratio ≤ 0.70` and `tps ≥ 20` → `Good`
  3. `memory_ratio ≤ 0.90` and `tps ≥ 8` → `Fair`
  4. otherwise → `Poor`
  If `tokens_per_second` is `None`, apply only the memory conditions.
  All thresholds live in `rating.rs` as named constants.
- **Quantizations** (`quant.rs`): parse from file names with
  `(?i)\b(IQ[1-4]_[A-Z0-9_]+|Q[2-8]_K(?:_[SML])?|Q[4-8]_[01]|BF16|F16|F32)\b`.
  Quality order for "best variant that fits":
  `F16/BF16 > Q8_0 > Q6_K > Q5_K_M > Q5_K_S > Q4_K_M > Q4_K_S > IQ4_XS > Q3_K_M > IQ3_M > Q3_K_S`.
  Never *recommend* below `Q3_K_S` (still listed, still downloadable).
- `best_variant(variants, budget)` → highest quality variant rated `Good`; if none, highest `Fair`.

### 4.4 `catalog` — Hugging Face

- Base URL `https://huggingface.co`. Header `User-Agent: Nido/<version> (+<repo url>)`.
  Optional `Authorization: Bearer <token>` (token from Keychain).
- Endpoints (verify response shapes and store JSON fixtures in tests):
  - Search: `GET /api/models?search=<q>&filter=gguf&sort=<downloads|trendingScore|lastModified>&direction=-1&limit=30`
    (pagination through the `Link` header).
  - Repo info: `GET /api/models/{repo_id}` (tags, pipeline_tag, gated, cardData, and the
    `gguf` summary field when available).
  - Files: `GET /api/models/{repo_id}/tree/main?recursive=true` → `path`, `size`, `lfs.oid` (SHA-256).
  - README: `GET /{repo_id}/raw/main/README.md`.
  - File download / range: `GET /{repo_id}/resolve/main/{path}` (follows redirect, supports `Range`).

```rust
pub struct ModelSummary {
    pub repo_id: String, pub author: String, pub name: String,
    pub downloads: u64, pub likes: u64, pub last_modified: String,
    pub tags: Vec<String>, pub pipeline_tag: Option<String>,
    pub gated: bool, pub size_label: Option<String>,
}

pub struct GgufFile { pub path: String, pub size: u64, pub sha256: Option<String>, pub split: Option<(u32, u32)> }
pub struct QuantVariant { pub quant: Quant, pub files: Vec<GgufFile>, pub total_size: u64 }

pub struct ModelDetails {
    pub summary: ModelSummary,
    pub readme_markdown: Option<String>,
    pub license: Option<String>,
    pub variants: Vec<QuantVariant>,   // grouped by quant, split parts merged
}
```

- Ignore `mmproj*` files and non-GGUF files in v1.
- **Cache** (SQLite `catalog_cache`): search 6 h, repo details 24 h, GGUF metadata forever
  (keyed by `repo_id + path + sha256`). When offline, serve cache and flag `stale = true`.
- **Rate limiting:** at most 4 concurrent HF requests; on `429`, exponential backoff with jitter.
- **Recommendations** (`recommend.rs`):
  1. Candidate pool = a bundled curated seed list (`recommend_seeds.json`, repo ids grouped by
     category: general, coding, small & fast, reasoning) **merged with** the top GGUF repos by
     downloads (refreshed with the cache).
  2. For each candidate, compute the best variant (§4.3) against `usable_bytes`.
  3. Drop candidates whose best rating is worse than `Fair`.
  4. Score = `quality(params, quant) × fit_bonus(rating) × log(downloads)`.
  5. Deduplicate by base model (`cardData.base_model`), keep the best repo.
  6. Return sections: **Best for this Mac** (top 6), **Fast & light**, **Coding**, **Most capable that fits**.

### 4.5 `download` — download manager

```rust
pub enum DownloadState {
    Queued,
    Downloading { downloaded: u64, total: u64, bytes_per_second: f64 },
    Paused { downloaded: u64, total: u64 },
    Verifying,
    Completed,
    Failed { error: AppError },
    Cancelled,
}

pub struct DownloadJob { pub id: JobId, pub repo_id: String, pub quant: Quant, pub files: Vec<GgufFile>, pub state: DownloadState }
```

- Temporary location: `<models_dir>/.downloads/<job_id>/<file>.part`.
- Resume with `Range: bytes=<len>-`. If the server replies `200` instead of `206`, restart the file.
- SHA-256 computed while streaming; on resume, re-hash the existing `.part` first.
  Mismatch → delete part, state `Failed(ChecksumMismatch)`.
- On success: atomic rename to `<models_dir>/<author>/<repo>/<file>`, insert into
  `installed_models`.
- Check free disk space before starting (`total_size + 1 GiB`), else `InsufficientDiskSpace`.
- Concurrency: setting `concurrent_downloads` (1–3, default 1).
- Progress events throttled to ≤ 10 per second per job.
- Queue persisted in SQLite; on app launch, unfinished jobs come back as `Paused`.
- On startup, reconcile `installed_models` with the files on disk (missing files → mark
  unavailable; never auto-delete user files).

### 4.6 `runtime` — llama-server management

**Sidecar:** `llama-server` built from the version pinned in `llama.cpp.version`, with
Metal, static libraries, embedded Metal shaders (`scripts/build-llama-server.sh`), output to
`src-tauri/binaries/llama-server-aarch64-apple-darwin`, declared in `bundle.externalBin`.
The core receives the binary path from the Tauri layer (no Tauri types in core).

**Launch command** (verify every flag with `llama-server --help` for the pinned version):

```
llama-server -m <first_part.gguf> --host 127.0.0.1 --port <random free port>
  --api-key <random per-launch key> -c <context_length> -ngl <999|n> -t <threads>
  -fa <auto|on|off> [-b <batch>] --jinja --no-webui
```

```rust
pub enum RuntimeState {
    Idle,
    Loading { model_id: ModelId, started_at_ms: u64, estimated_ms: u64 },
    Ready { model_id: ModelId, load_options: LoadOptions },
    Error { model_id: Option<ModelId>, error: AppError },
}
```

- `load_model(model_id, load_options)`:
  1. Cancel any in-flight generation.
  2. Stop the current server: `SIGTERM`, then `SIGKILL` after 5 s.
  3. Spawn the new server, capture stderr into a ring buffer (last 200 lines).
  4. Poll `GET /health` every 250 ms until `200` (timeout 120 s, or process exit → error).
  5. Emit state changes through a channel.
- **Latest wins:** each switch gets a generation token; stale switches abort silently.
- **Fallback:** if loading fails, try to reload the previous model and surface the error.
  Detect out-of-memory messages in stderr → `OutOfMemory`.
- Load progress: llama-server does not expose it; show an estimated progress based on
  `weights_bytes` and a measured disk-read rate, then snap to 100% on `/health = 200`.
- One loaded model at a time (v1). Kill the child on app exit; write a PID file and kill
  a stale server on next launch.

**Chat** (`chat.rs`, `sse.rs`): `POST /v1/chat/completions` with `stream: true`.
Request body: `messages`, `temperature`, `top_p`, `top_k`, `min_p`, `repeat_penalty`,
`seed`, `max_tokens`, and `chat_template_kwargs: { enable_thinking }` when the model
supports a thinking toggle. Parse SSE deltas `content` and `reasoning_content`.
Use the server's final `timings.predicted_per_second` when present, otherwise compute it.
Cancellation = drop the HTTP request.

```rust
pub enum GenerationEvent {
    Started { message_id: String },
    ReasoningDelta { text: String },
    ContentDelta { text: String },
    Finished { tokens_per_second: Option<f32>, token_count: Option<u32>, stopped: bool },
    Error { error: AppError },
}
```

### 4.7 `options` — generation & load options

```rust
pub struct GenerationOptions {
    pub system_prompt: Option<String>,
    pub temperature: f32, pub top_p: f32, pub top_k: u32, pub min_p: f32,
    pub repeat_penalty: f32, pub seed: Option<i64>, pub max_tokens: Option<u32>,
    pub thinking: Option<bool>,
}

pub struct LoadOptions {
    pub context_length: u32,          // default 8192
    pub gpu_layers: GpuLayers,        // All | Count(u32)
    pub flash_attention: FlashAttention, // Auto | On | Off
    pub threads: Option<u32>,         // None = performance cores
    pub batch_size: Option<u32>,
}

pub enum Preset { Precise, Balanced, Creative, Custom }
```

| Preset | temperature | top_p | top_k | min_p | repeat_penalty |
|---|---|---|---|---|---|
| Precise | 0.2 | 0.90 | 40 | 0.05 | 1.05 |
| Balanced (default) | 0.7 | 0.95 | 40 | 0.05 | 1.10 |
| Creative | 1.0 | 0.98 | 100 | 0.02 | 1.10 |

**Resolution order** (later wins): built-in defaults → global default preset (Settings) →
per-model defaults (`model_defaults`) → per-chat override (`chats.options_override`).

**Generation options** apply instantly (sent with each request). **Load options** require a
model reload; the UI must say so and use an explicit **Apply** button.

### 4.8 `storage`

SQLite database at `<app_data_dir>/nido.db`, WAL mode, foreign keys on, migrations via
`rusqlite_migration`. Schema in §7. All access goes through repository functions in
`storage/*`; no SQL in the Tauri layer.

---

## 5. Tauri layer (`src-tauri`)

### 5.1 Window

```jsonc
// tauri.conf.json (excerpt) — verify keys against the pinned Tauri 2 version
{
  "identifier": "io.github.<github-username>.nido",   // Open question §15
  "app": {
    "macOSPrivateApi": true,               // required for transparent window
    "windows": [{
      "label": "main",
      "title": "Nido",
      "width": 1200, "height": 780, "minWidth": 860, "minHeight": 560,
      "titleBarStyle": "Overlay",
      "hiddenTitle": true,
      "transparent": true,
      "trafficLightPosition": { "x": 18, "y": 22 },
      "windowEffects": { "effects": ["sidebar"], "state": "followsWindowActiveState" }
    }]
  },
  "bundle": {
    "targets": ["app", "dmg"],
    "externalBin": ["binaries/llama-server"],
    "macOS": { "minimumSystemVersion": "13.0" }
  }
}
```

- Only the sidebar is translucent (vibrancy); the content area paints an opaque background.
- A `data-tauri-drag-region` strip spans the top of the window (sidebar header + content header).
- **Decision:** Settings is an in-app modal inside the main window, not a separate OS window.

### 5.2 Native menu

Keep the standard macOS menus (App, Edit — required for copy/paste in inputs, View, Window)
and add: App → *Settings… ⌘,*; File → *New Chat ⌘N*; View → *Marketplace ⇧⌘M*,
*Toggle Sidebar ⌃⌘S*. Menu actions emit events handled by the frontend.

### 5.3 Commands

All commands are `async`, return `Result<T, AppError>`, and live in `commands/*`.
DTOs derive `Serialize`, `Deserialize`, and `ts_rs::TS` (exported to `ui/src/lib/api/types`).

| Area | Command | Returns |
|---|---|---|
| Hardware | `get_hardware_profile()` | `HardwareProfile` |
| | `get_memory_snapshot()` | `MemorySnapshot` |
| | `rescan_hardware()` | `HardwareProfile` |
| Catalog | `search_models(query: SearchQuery)` | `Page<ModelSummary>` |
| | `get_model_details(repo_id)` | `ModelDetails` |
| | `estimate_variant(repo_id, quant, context_length?)` | `Estimate` |
| | `quick_rating(repo_id)` | `QuickRating` (best variant, approximate, §6.7) |
| | `get_recommendations()` | `Vec<RecommendationSection>` |
| Downloads | `start_download(repo_id, quant)` | `JobId` |
| | `pause_download(id)` / `resume_download(id)` / `cancel_download(id)` | `()` |
| | `list_downloads()` | `Vec<DownloadJob>` |
| | `subscribe_downloads(channel: Channel<DownloadEvent>)` | `()` |
| Models | `list_installed_models()` | `Vec<InstalledModel>` |
| | `delete_model(id)` | `()` |
| | `reveal_model_in_finder(id)` | `()` |
| | `get_model_defaults(id)` / `set_model_defaults(id, options)` | `GenerationOptions` / `()` |
| Runtime | `get_runtime_state()` | `RuntimeState` |
| | `subscribe_runtime(channel: Channel<RuntimeState>)` | `()` |
| | `load_model(model_id, load_options)` / `unload_model()` | `()` |
| Chats | `list_chats()` | `Vec<ChatSummary>` |
| | `create_chat(model_id?)` | `Chat` |
| | `get_chat(id)` | `ChatWithMessages` |
| | `rename_chat(id, title)` / `delete_chat(id)` | `()` |
| | `set_chat_model(id, model_id)` | `()` (inserts an `event` message) |
| | `set_chat_options(id, options_override)` | `()` |
| | `export_chat_markdown(id)` | `String` |
| Generation | `send_message(chat_id, content, channel: Channel<GenerationEvent>)` | `MessageId` |
| | `regenerate(message_id, model_id?, channel)` | `MessageId` |
| | `stop_generation(chat_id)` | `()` |
| Settings | `get_settings()` / `update_settings(patch)` | `Settings` |
| | `set_hf_token(token?)` / `has_hf_token()` | `()` / `bool` |

Streaming uses Tauri 2 **Channels** (`tauri::ipc::Channel<T>`), not global events.

### 5.4 Capabilities

Minimal: core window/app permissions, `opener` restricted to `https://*` URLs, `dialog`
(folder picker for models directory), `autostart`. No `fs` or `shell` permissions for the
frontend: the sidecar is spawned from Rust.

---

## 6. Frontend (`ui`)

### 6.1 State (Svelte 5 runes, `lib/stores/*.svelte.ts`)

| Store | Holds |
|---|---|
| `hardware` | `HardwareProfile`, latest `MemorySnapshot` |
| `settings` | `Settings`, `update(patch)` with optimistic UI |
| `runtime` | `RuntimeState`, derived `activeModel`, `isReady` |
| `models` | installed models, refresh |
| `downloads` | jobs map from channel, derived `activeCount` |
| `chats` | chat list grouped by date, current chat, messages, streaming buffer |
| `ui` | `sidebarCollapsed`, `settingsOpen`, `settingsSection`, `modelPickerOpen`, toasts |

`lib/api/*.ts` wraps every command with typed functions; components never call `invoke` directly.

### 6.2 Design system

Tokens are CSS custom properties in `app.css`, exposed to Tailwind via `@theme`.
Themes: `light`, `dark` (and `system`), toggled with `data-theme` on `<html>`.
`data-contrast="more"` strengthens borders and secondary text.

| Token group | Values |
|---|---|
| Font | `-apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui, sans-serif`; mono `"SF Mono", ui-monospace, Menlo` |
| Font sizes | 12 / 13 / 15 (body, chat) / 17 / 22 / 28 px, scaled by the Text size setting via root `font-size` |
| Spacing | 4 px base: 4, 8, 12, 16, 20, 24, 32, 48 |
| Radii | `sm 6`, `md 10`, `lg 14`, `xl 20`, `full` |
| Shadows | `sm` (cards), `md` (popovers), `lg` (modals) — soft, low-opacity, larger blur in dark mode |
| Light | bg `#FFFFFF`, surface `#F5F5F7`, elevated `#FFFFFF`, border `rgba(0,0,0,.08)`, text `#1D1D1F`, text-secondary `#6E6E73` |
| Dark | bg `#1C1C1E`, surface `#2C2C2E`, elevated `#3A3A3C`, border `rgba(255,255,255,.08)`, text `#F5F5F7`, text-secondary `#A1A1A6` |
| Accent | `blue` (default), `purple`, `pink`, `orange`, `green`, `graphite` — each with base / hover / subtle |
| Rating | good `#34C759`, fair `#FF9F0A`, poor `#FF3B30`, won't fit = text-secondary (dark-mode variants slightly brighter) |

All components use tokens; no hard-coded colors, radii, or durations.

### 6.3 Motion system (`lib/motion`)

```ts
// tokens.ts
export const duration = { instant: 100, fast: 150, base: 250, slow: 350 } as const;
export const easing = {
  standard: 'cubic-bezier(0.2, 0.8, 0.2, 1)',    // JS: cubicOut
  emphasized: 'cubic-bezier(0.3, 0, 0, 1)',      // JS: quintOut
  exit: 'cubic-bezier(0.4, 0, 1, 1)',            // JS: cubicIn
} as const;
export const springs = {
  snappy: { stiffness: 0.2, damping: 0.75 },
  gentle: { stiffness: 0.1, damping: 0.6 },
} as const;
export const stagger = { step: 30, maxItems: 10 } as const;
```

- `transitions.ts` exports the only transitions components may use: `fadeSlide`,
  `scaleFade`, `slidePanel`, `staggered(index)`, `crossfadePair`. They read
  `reduced.current` and collapse to a 100 ms opacity fade when motion is reduced.
- `reduced.svelte.ts`: `reduced.current = setting === 'on' || (setting === 'system' && matchMedia('(prefers-reduced-motion: reduce)').matches)`.
- CSS durations come from variables (`--dur-fast`, …) set to `1ms` when reduced (not `0`,
  so `transitionend` still fires).
- Route changes use the View Transitions API in `onNavigate` when
  `document.startViewTransition` exists; otherwise fall back to `fadeSlide`.

**Animation catalog**

| Element | Animation |
|---|---|
| App launch | Sidebar then content fade + rise 6 px, staggered |
| Sidebar active item | Background pill slides between items (`crossfade`) |
| Space change | Fade + 8 px slide (View Transition) |
| Marketplace tabs | Underline indicator slides; content crossfades |
| Model cards | Staggered appear (30 ms); lift 2 px + shadow on hover |
| Rating badge | Small spring pop on first appearance; color tween when it changes |
| Model detail panel | Slides in from the right with `gentle` spring; backdrop fades |
| Settings modal | Backdrop blur + dim fades in; modal scales 0.96 → 1 with fade |
| Settings sections | Indicator slides in internal sidebar; content crossfades |
| Model picker | Popover scales from its trigger origin + fade; rows staggered |
| Model switch | Check mark draws; trigger label crossfades and width animates |
| Model loading | Progress ring in trigger; green pulse when ready |
| Options presets | Sliders tween to new values |
| Messages | Each message fades + rises 4 px; streaming caret blinks |
| "Switched to…" divider | Line grows from center, label fades in |
| Downloads | Progress bar tweens; check mark draws on completion |
| Loading content | Shimmering skeletons, never spinners for lists |
| Toasts | Slide up + fade from bottom-right, auto-dismiss 4 s |

### 6.4 Layout & navigation

```
┌─────────────────┬───────────────────────────────────────────┐
│ ● ● ●           │  (drag region)              header actions │
│ + New chat  ⌘N  │                                           │
│ ─────────────   │                                           │
│ Today           │                                           │
│   Chat title    │              Current space                │
│ Yesterday       │                                           │
│   …             │                                           │
│ ─────────────   │                                           │
│ ◇ Marketplace   │                                           │
│ ↓ 2 (downloads) │                                           │
│ ─────────────   │                                           │
│ ● Qwen3 8B Ready│                                           │
│ ⚙ Settings  ⌘,  │                                           │
└─────────────────┴───────────────────────────────────────────┘
```

- Sidebar width 260 px, collapsible (⌃⌘S) with a slide animation.
- Chat groups: Today, Yesterday, Previous 7 days, Previous 30 days, Older.
- Chat item: title, hover actions (rename, delete); context menu with the same actions.
- Footer: runtime status (model name + state dot) — click opens the model picker.

### 6.5 Chat screen

- **Header:** chat title (double-click to rename), overflow menu: Rename, Export as Markdown, Delete.
- **Message list:** centered column, max width 760 px.
  - User messages: right-aligned bubble (surface color).
  - Assistant messages: full-width plain text with Markdown.
  - Reasoning: collapsible block "Thought for 12s" above the answer, collapsed by default.
  - Hover actions: Copy, Regenerate (split button → "Regenerate with…" model list), Info
    tooltip "Qwen3 8B · Q4_K_M · Balanced · 27 tok/s".
  - `event` messages render as `SwitchDivider` ("Switched to Llama 3.2 3B").
  - Auto-scroll sticks to bottom unless the user scrolled up; then show a "Jump to latest" pill.
- **Composer:** auto-growing textarea (1–10 lines). Enter sends, Shift+Enter inserts a newline.
  Bottom row: `ModelPicker` trigger, `ModelOptions` trigger, Send button.
  During generation Send becomes Stop (also ⌘. and Esc).
  Disabled with an inline reason when no model is ready ("Load a model to start chatting").
- **Empty chat:** centered greeting "What can I help you with?" and the model picker.
- **No models installed:** empty state with CTA "Browse the Marketplace".
- **Markdown:** `marked` → `DOMPurify` → DOM; code blocks highlighted with `shiki`
  (languages lazy-loaded), language label + Copy button; streaming re-render throttled
  with `requestAnimationFrame`. Links open in the default browser.
- **Chat title:** first user message truncated to 50 characters (auto-titling with the model is post-1.0).

### 6.6 Model picker & model options

**ModelPicker** (popover anchored to the composer trigger, shortcut ⌘/):

```
┌──────────────────────────────────────────┐
│ 🔍 Search models                          │
├──────────────────────────────────────────┤
│ RECENT                                    │
│ ✓ Qwen3 8B         Q4_K_M  Good  ~28 t/s  │
│   Llama 3.2 3B     Q8_0    Good  ~45 t/s  │
│ INSTALLED                                 │
│   Mistral Small    Q4_K_M  Fair  ~11 t/s  │
│   Gemma 3 27B      Q4_K_M  Won't fit now  │
├──────────────────────────────────────────┤
│ Thinking                          [ ◯ ]   │   (only if the model supports it)
├──────────────────────────────────────────┤
│ + Get more models          → Marketplace  │
└──────────────────────────────────────────┘
```

- Lists installed models only; ratings recomputed on open with `effective_budget` (live memory).
- Multiple quantizations of one repo → submenu.
- Arrow keys navigate, Enter selects, Esc closes, typing filters.
- Selecting a model calls `set_chat_model` then `load_model`; the trigger shows the loading ring.
- "Won't fit now" items stay selectable with a confirmation explaining the risk.

**ModelOptions** (panel sliding up from the composer):

- Preset segmented control: Precise · Balanced · Creative · Custom (editing any value → Custom).
- Groups:

| Group | Controls | Applies |
|---|---|---|
| Instructions | System prompt (textarea) | Instantly |
| Sampling | Temperature, Top P, Top K, Min P, Repeat penalty (sliders + numeric input), Seed | Instantly |
| Output | Max response length | Instantly |
| Memory | Context length (4K, 8K, 16K, 32K, model max) + live memory estimate | Reload required |
| Advanced (collapsed) | GPU layers, Flash attention, Threads, Batch size | Reload required |

- Reload-required changes show a notice "Applying will reload the model (~4 s)" and an **Apply** button.
- Scope toggle: "This chat" (default) / "Default for this model".
- "Reset to defaults" restores the resolved defaults (§4.7).

### 6.7 Marketplace

**Tabs:** Recommended · Explore · Installed (nested routes, sliding indicator). A downloads
button with a count badge sits in the header and opens `DownloadsPopover`.

**Recommended**
- `HardwareCard`: "Your Mac — MacBook Pro · Apple M3 Pro · 18 GB · ~150 GB/s · 13.5 GB usable for models".
- Sections from `get_recommendations()`: Best for this Mac, Fast & light, Coding, Most capable that fits.

**Explore**
- Search field (debounce 300 ms), filters: Size (≤3B, 3–8B, 8–15B, 15–35B, 35B+),
  Task (from tags), Compatibility (Good only · Good & Fair · All), Sort (Most downloaded,
  Trending, Recently updated, Best fit).
- Infinite scroll grid of `ModelCard`.
- **Card rating strategy:** fetching GGUF headers for every card is too expensive. Cards
  call `quick_rating(repo_id)` lazily when visible (IntersectionObserver, max 4 concurrent):
  it fetches the file tree (sizes) and uses cached metadata if any; otherwise it estimates
  the KV cache from the parameter count. Such ratings carry `is_approximate = true` and
  display a `~` prefix. The detail panel always computes exact estimates from GGUF headers.

**ModelCard:** name, author, size label, rating badge (best variant), est. speed,
downloads, "Installed" tag when relevant.

**ModelDetailPanel** (slide-over from the right, 560 px):
- Header: name, author, downloads, likes, license, "Gated" badge when relevant.
- Context length selector for estimates (4K / 8K / 16K / 32K).
- `MemoryGauge`: "Will use 9.2 GB of 13.5 GB available".
- `VariantTable`: Quant · Size · Memory needed · Est. speed · Rating · Action;
  the best variant is preselected and highlighted.
- Primary button: Download (or "Open in chat" if installed, or "Requires access on
  Hugging Face" with a link + hint to add a token in Settings when gated).
- README rendered below (sanitized Markdown).

**Installed**
- Disk usage bar ("48.2 GB used by models · 212 GB free").
- Rows: name, quant, size, last used, rating; actions: Chat, Reveal in Finder, Delete
  (confirmation dialog; disabled while the model is loaded).

**DownloadsPopover:** jobs with progress bar, speed, remaining time, Pause/Resume/Cancel,
"Verifying…" and "Installed" states, Retry on failure.

### 6.8 Settings modal

- 760 × 540 px, centered, over a blurred + dimmed backdrop. Close button, Esc, focus trap.
  Reopens on the last visited section.
- Internal sidebar (200 px) with icons; content scrolls independently.

| Section | Controls |
|---|---|
| **General** | Default model (select), Default preset, New chats use (Last used model / Default model), Launch at login |
| **Appearance** | Theme (System / Light / Dark), Accent color (swatches), Density (Comfortable / Compact) |
| **Accessibility** | Reduce motion (System / On / Off), Increase contrast, Text size (S / M / L / XL), Always show focus ring |
| **Models & Storage** | Models folder (path + Change… + Reveal), Disk usage, Clean up incomplete downloads |
| **Engine** | Context length, GPU layers, Flash attention, Threads, Batch size, Context length used for estimates |
| **Downloads** | Concurrent downloads (1–3), Bandwidth limit (post-1.0 if complex), Hugging Face token (Add / Remove, stored in Keychain) |
| **Hardware** | Detected profile (read-only table), memory budget explanation, Re-scan hardware |
| **About** | App version, llama.cpp version, license, GitHub link, Open logs folder, Third-party notices |

Changing a setting applies immediately (no Save button), except Engine values, which follow
the reload rule of §4.7.

### 6.9 Strings (i18n)

- Every user-facing string lives in `lib/i18n/en.json`, accessed with `t('chat.composer.placeholder')`.
- Simple interpolation (`{count}`) and plural forms (`one` / `other`).
- No hard-coded user-facing strings in components (enforced in review).

### 6.10 Accessibility

- WCAG 2.1 AA contrast in both themes (and stronger with Increase contrast).
- Full keyboard navigation; visible focus rings (always visible when the setting is on).
- bits-ui primitives for correct ARIA roles; dialogs trap focus and restore it on close.
- Streaming: an `aria-live="polite"` region announces "Response complete", never per token.
- Text size scales the whole UI via root font size; layouts must not break at XL.
- Reduce motion respected everywhere (§6.3).

### 6.11 Keyboard shortcuts

| Shortcut | Action |
|---|---|
| ⌘N | New chat |
| ⇧⌘M | Marketplace (⌘M is reserved by macOS for Minimize) |
| ⌘, | Settings |
| ⌘/ | Open model picker |
| ⌘. or Esc | Stop generation |
| ⌃⌘S | Toggle sidebar |
| ⇧⌘⌫ | Delete current chat (with confirmation) |
| ⌘F | Search chats (milestone 0.6) |

### 6.12 States

Every screen defines loading (skeletons), empty (illustration + one action), error
(message + Retry), and offline (cached data + "Offline" pill) states.

---

## 7. Data model (SQLite)

```sql
CREATE TABLE chats (
  id               TEXT PRIMARY KEY,          -- UUID v7
  title            TEXT NOT NULL,
  model_id         TEXT,                      -- installed_models.id
  options_override TEXT,                      -- JSON, partial GenerationOptions
  created_at       INTEGER NOT NULL,          -- unix ms
  updated_at       INTEGER NOT NULL
);
CREATE INDEX idx_chats_updated ON chats(updated_at DESC);

CREATE TABLE messages (
  id                TEXT PRIMARY KEY,
  chat_id           TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
  role              TEXT NOT NULL CHECK (role IN ('system','user','assistant','event')),
  content           TEXT NOT NULL,
  reasoning         TEXT,
  model_id          TEXT,
  options_snapshot  TEXT,                     -- JSON, full resolved GenerationOptions
  tokens_per_second REAL,
  token_count       INTEGER,
  status            TEXT NOT NULL DEFAULT 'complete' CHECK (status IN ('complete','stopped','error')),
  created_at        INTEGER NOT NULL
);
CREATE INDEX idx_messages_chat ON messages(chat_id, created_at);

CREATE TABLE installed_models (
  id            TEXT PRIMARY KEY,             -- "<repo_id>:<quant>"
  repo_id       TEXT NOT NULL,
  quant         TEXT NOT NULL,
  display_name  TEXT NOT NULL,
  files         TEXT NOT NULL,                -- JSON [{ path, size, sha256 }]
  total_bytes   INTEGER NOT NULL,
  metadata      TEXT NOT NULL,                -- JSON GgufMetadata
  available     INTEGER NOT NULL DEFAULT 1,   -- 0 if files are missing on disk
  installed_at  INTEGER NOT NULL,
  last_used_at  INTEGER
);

CREATE TABLE model_defaults (
  model_id TEXT PRIMARY KEY REFERENCES installed_models(id) ON DELETE CASCADE,
  options  TEXT NOT NULL                      -- JSON GenerationOptions + preset
);

CREATE TABLE downloads (
  id         TEXT PRIMARY KEY,
  repo_id    TEXT NOT NULL,
  quant      TEXT NOT NULL,
  files      TEXT NOT NULL,                   -- JSON
  state      TEXT NOT NULL,                   -- JSON DownloadState
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE catalog_cache (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,                   -- JSON
  fetched_at INTEGER NOT NULL
);
```

---

## 8. Settings schema

Stored as `<app_data_dir>/settings.json`, validated on load (unknown keys dropped, missing
keys defaulted, `version` field for migrations).

```ts
interface Settings {
  version: 1;
  general: {
    defaultModelId: string | null;
    defaultPreset: 'precise' | 'balanced' | 'creative';
    newChatModel: 'lastUsed' | 'default';
    launchAtLogin: boolean;
  };
  appearance: {
    theme: 'system' | 'light' | 'dark';
    accentColor: 'blue' | 'purple' | 'pink' | 'orange' | 'green' | 'graphite';
    density: 'comfortable' | 'compact';
  };
  accessibility: {
    reduceMotion: 'system' | 'on' | 'off';
    increaseContrast: boolean;
    textSize: 's' | 'm' | 'l' | 'xl';
    alwaysShowFocusRing: boolean;
  };
  models: { directory: string };                 // default <app_data_dir>/models
  engine: {
    contextLength: number;                        // 8192
    gpuLayers: 'all' | number;
    flashAttention: 'auto' | 'on' | 'off';
    threads: 'auto' | number;
    batchSize: number | null;
    estimateContextLength: number;                // 8192
  };
  downloads: { concurrent: 1 | 2 | 3 };
  ui: { sidebarCollapsed: boolean; lastSettingsSection: string };
}
```

The Hugging Face token is **never** stored here (Keychain only).

---

## 9. Error handling & logging

```rust
#[derive(Serialize, TS)]
pub struct AppError { pub code: ErrorCode, pub message: String, pub details: Option<String> }

pub enum ErrorCode {
    HardwareDetectionFailed, NetworkUnavailable, HfRateLimited, HfUnauthorized, HfGated,
    NotFound, InvalidGguf, InsufficientDiskSpace, ChecksumMismatch, DownloadFailed,
    ModelLoadFailed, OutOfMemory, RuntimeCrashed, GenerationFailed, Database, Io, Cancelled,
}
```

- The frontend maps `code` to an actionable message in `en.json`, e.g.
  `OutOfMemory` → "Not enough memory for this model. Try a smaller quantization like Q4_K_M or a shorter context."
- Toasts for transient errors; inline errors for forms and panels.
- Logs: `tracing` to `~/Library/Logs/<identifier>/nido.log`, daily rotation, 7 files kept.
  llama-server stderr is logged at `debug`. Never log the HF token or message contents.

---

## 10. Security & privacy

- No telemetry, no analytics. Network access only to Hugging Face (and GitHub for update checks, post-1.0).
- llama-server binds to `127.0.0.1` on a random free port with a random per-launch API key.
- HF token stored in the macOS Keychain (`keyring`).
- Strict CSP; Markdown always sanitized with DOMPurify; external links open in the default
  browser through `opener`, `https` only.
- Minimal Tauri capabilities (§5.4).
- Downloaded files verified by SHA-256 before use.

---

## 11. Testing strategy

| Area | Tests |
|---|---|
| `hardware` | Chip name parsing, chip table lookups (incl. binned chips), budget math; detection itself behind a trait so it can be mocked |
| `gguf` | Synthetic GGUF builder in test utils: v2/v3, every value type, nested arrays, early stop, truncated files, missing keys; `RangeReader` against wiremock |
| `estimate` | KV formula with known architectures, overhead, speed, every rating boundary, best-variant selection, quant parsing from real file names |
| `catalog` | Parsing of recorded HF JSON fixtures, split-file grouping, mmproj exclusion, cache TTL, 429 backoff (wiremock) |
| `download` | Resume (206), restart (200), checksum mismatch, disk-space check, persistence across restart (temp dirs + wiremock) |
| `runtime` | A fake llama-server (small axum app in tests) for health polling, SSE parsing, cancellation, latest-wins switching, fallback |
| `storage` | Migrations up from empty, repository CRUD, cascade deletes |
| Frontend | vitest + @testing-library/svelte for stores, `t()`, formatters, ModelPicker keyboard navigation, reduced-motion fallbacks |
| Manual QA | Checklist per milestone in the PR description (Tauri WebDriver e2e is not available on macOS) |

---

## 12. Milestones

Work strictly in order. Each milestone ends with all checks green (§13.4) and a short
summary against its acceptance criteria.

### M0 — Repository bootstrap
- Cargo workspace (`nido-core`, `nido-cli`, `src-tauri`), `rust-toolchain.toml`.
- SvelteKit + Svelte 5 + TypeScript strict + Tailwind v4 + bits-ui in `ui/`, `adapter-static`.
- Tauri 2 app wired to `ui/`, window config from §5.1 (without sidecar yet).
- Lint/format: `rustfmt`, `clippy`, `prettier` (+ svelte plugin), `eslint`, `svelte-check`.
- GitHub Actions on `macos-14`: fmt, clippy, tests, svelte-check, vitest.
- License files, README stub, CONTRIBUTING, CODE_OF_CONDUCT, `.gitignore`.

**Done when:** `cargo test`, `pnpm -C ui check`, `pnpm -C ui test` pass and
`pnpm tauri dev` opens an empty transparent-sidebar window with traffic lights in place.

### M1 (v0.1) — Core: hardware, GGUF, estimates
- `hardware` (§4.1), `gguf` (§4.2), `estimate` (§4.3) with tests (§11).
- `nido-cli` commands:
  - `nido-cli hardware` → prints the profile and memory budget.
  - `nido-cli inspect <path | repo_id/file.gguf>` → prints `GgufMetadata` (remote via Range).
  - `nido-cli estimate <repo_id> --quant Q4_K_M --ctx 8192` → breakdown + rating.

**Done when:** the three commands work on a real Apple Silicon Mac against a real HF repo,
and unit tests cover every rating boundary and GGUF value type.

### M2 (v0.2) — App shell & design system
- Design tokens, themes, accent colors, density, contrast (§6.2).
- Motion system with reduced-motion handling (§6.3).
- AppShell, Sidebar (with placeholder chats), routing with view transitions, empty Chat
  and Marketplace pages, native menu and shortcuts (§5.2, §6.11).
- Settings modal with all sections laid out; General, Appearance, Accessibility fully
  working and persisted (`get_settings` / `update_settings`); Hardware section showing real data.
- `en.json` + `t()`; UI component library (`components/ui`).

**Done when:** theme/accent/text size/reduce motion change the UI live and persist across
restarts; every navigation and modal is animated and becomes a plain fade with Reduce motion on.

### M3 (v0.3) — Marketplace (read-only)
- `catalog` (§4.4) incl. cache and recommendations; commands of §5.3 (Catalog).
- Recommended, Explore (search, filters, sort, infinite scroll, lazy quick ratings),
  ModelDetailPanel with exact estimates and context selector.

**Done when:** searching "qwen" lists GGUF repos with ratings; the detail panel shows a
variant table with memory, speed, and ratings; Recommended shows sensible sections for the
machine; the app works offline with cached data.

### M4 (v0.4) — Downloads & installed models
- `download` (§4.5), `installed_models` table, commands (Downloads, Models).
- DownloadsPopover, Installed tab, delete, reveal in Finder, disk usage, models folder setting.

**Done when:** a download can be paused, resumed (also after quitting the app), verified,
and appears in Installed; a corrupted file fails with `ChecksumMismatch`; split models work.

### M5 (v0.5) — Chat & runtime
- `scripts/build-llama-server.sh`, sidecar bundling, `runtime` (§4.6), `options` (§4.7), storage for chats/messages.
- Chat screen (§6.5), ModelPicker and ModelOptions (§6.6), sidebar chat list with real data.

**Done when:** a user can install a model, start a chat, stream answers with Markdown and
code highlighting, stop generation, switch model mid-chat (divider shown, previous model
unloaded), change presets instantly, change context length with Apply + reload, and find
the conversation after restarting the app.

### M6 (v0.6) — Power features & polish
- Regenerate with another model, per-model defaults, Thinking toggle + reasoning block,
  export chat as Markdown, chat search (⌘F), all empty/error/offline states, accessibility
  audit fixes, performance pass (long chats, large lists).

**Done when:** every item in §6 is implemented and an accessibility review (keyboard only +
VoiceOver smoke test + contrast check) passes.

### M7 (v1.0) — Release
- Release workflow: build `.dmg` on tag, attach to GitHub Release, checksums.
- README with screenshots/GIFs, installation notes (Gatekeeper without notarization),
  Homebrew cask (optional), third-party notices (llama.cpp MIT).

---

## 13. Conventions

### 13.1 Language
Everything is in **English**: UI, identifiers, comments, docs, commits, issues.

### 13.2 Rust
- `rustfmt` default, `clippy -D warnings` (pedantic not required).
- Public items documented with `///`. No `unwrap()`/`expect()` outside tests and `main` setup.
- Errors: `thiserror` enums per module, converted to `AppError` at the Tauri boundary.
- Blocking work (`system_profiler`, hashing) in `spawn_blocking`.

### 13.3 Frontend
- Svelte 5 runes only (`$state`, `$derived`, `$effect`, `$props`); state in `.svelte.ts` files.
- Components never call `invoke` directly (use `lib/api`), never import `svelte/transition`
  directly (use `lib/motion`), never hard-code user-facing strings (use `t()`), never
  hard-code colors/radii/durations (use tokens).
- File names: components `PascalCase.svelte`, modules `camelCase.ts`.

### 13.4 Checks before any task is reported done
```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -C ui lint
pnpm -C ui check
pnpm -C ui test
```

### 13.5 Git
- Conventional Commits: `feat(core): …`, `fix(ui): …`, `chore(ci): …`, `docs: …`.
- One milestone = one branch (`m1-core`, `m2-shell`, …), small focused commits.

---

## 14. Open-source setup & release

- License: dual **MIT OR Apache-2.0**.
- README: pitch, screenshots/GIFs, features, requirements (Apple Silicon, macOS 13+),
  install, build from source, roadmap, contributing.
- CONTRIBUTING: setup, checks, commit style, how to add a chip to the chip table (good first issue).
- Issue templates: bug report (include Hardware section copy from Settings), feature request.
- Unsigned builds show a Gatekeeper warning; document the workaround. Apple notarization
  ($99/year developer account) can come later.

---

## 15. Open questions

1. **Name availability:** confirm "Nido" is free on GitHub, crates.io, and as a domain.
2. **Bundle identifier:** `io.github.<github-username>.nido` or a custom domain.
3. **llama.cpp version** to pin, and confirmation of llama-server flags/fields for it
   (`--no-webui`, `-fa`, `chat_template_kwargs`, `reasoning_content`, `timings`).
4. **Curated seed list** for recommendations (`recommend_seeds.json`): which repos per category.
5. **Minimum macOS version:** 13.0 proposed (view transitions are feature-detected).
