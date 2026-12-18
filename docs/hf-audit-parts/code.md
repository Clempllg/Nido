# HF audit, code-side findings (no Hugging Face traffic)

Date of measurement: 2026-12-18 (UTC). `reqwest` locked at 0.13.5 (Cargo.lock). All numbers below
come from reading the code at `origin/main` of this worktree, or from local servers only.

## Current behaviour (file:line references, `crates/nido-core/src` unless noted)

| Topic | Facts |
|---|---|
| Client config (catalog) | `reqwest::Client` with 10 s connect, 30 s total timeout, default redirect policy (`catalog/hf_client.rs:151-156`). 4 concurrent requests max via a `Semaphore` (`:19`, `:157`), shared with ranged GGUF reads. |
| Retry/backoff (catalog) | Retries 429 and 500-504 except 501 (`hf_client.rs:224`), up to 4 retries, delay = 500 ms x 2^attempt + up to 50 % jitter (`:76-102`). `Retry-After` is read only as integer seconds (HTTP-date ignored) and combined with `max(computed)`, then the **whole delay is capped at 30 s** (`:100`). Total back-off without `Retry-After` is about 7.5 to 11 s, far below a 300 s fixed window: when `r=0`, all retries are very likely wasted and each one is another request. |
| RateLimit headers | Never read. `grep -i ratelimit` finds nothing in `catalog/` or `download/`. No per-bucket "blocked until" state; each call retries independently. |
| Error mapping (catalog) | By status only (`hf_client.rs:289-300`, `:316-325`): 404 NotFound, 401/403 Unauthorized, 429 RateLimited, anything else `Status(n)`. `Status(n)` and `Network` both surface as `ErrorCode::NetworkUnavailable` / "Unexpected Hugging Face response" (`catalog/mod.rs:97-100`). **402 is just `Status(402)`**, no dedicated code. `X-Error-Code` / `X-Error-Message` never read. 5xx counts as transient, so the stale cache is served (`:is_transient`). |
| Error mapping (downloads) | `download/error.rs:97-112`: 401 HfUnauthorized, 403 HfGated, 404 NotFound, 429 HfRateLimited, other statuses DownloadFailed. Retryable: Network, Truncated, RestartFile, HTTP 429 and >= 500 (`:69-75`). 402, 400, 410 are non-retryable and map to a generic "The download failed". 416 with an existing part restarts the file from zero (`engine.rs:359-365`) instead of checking the hash. Download retries: 4, 1 s x 2^n, no `Retry-After` reading (`download/mod.rs:49-64`, `engine.rs:279`). |
| TTLs | Search 6 h, details/tree/README 24 h, recommendations 6 h (constant `RECOMMENDATIONS_TTL_MS` is **declared but unused**: recommendations are not cached as a whole), GGUF metadata forever (`catalog/cache.rs:14-21`). Expired entries are served as `stale` on transient errors (`catalog/mod.rs:166-195`). |
| Cache keys | `search:{query}:{sort}:{task}:{cursor}:{limit}`, `details:{repo}`, `tree:{repo}`, `readme:{repo}`, `gguf:{repo}:{path}:{sha256}` (`mod.rs:207-214`, `:279-285`). Nothing is keyed by commit sha. |
| Revision handling | Hard-coded `main`: `resolve_url` (`hf_client.rs:195-201`), `/tree/main?recursive=true` (`:269-272`), `/raw/main/README.md`. The commit `sha` is parsed nowhere and no sidecar stores it. The download stores `size` and `sha256` of the job files in the DB (`download/mod.rs:646`) but not a commit id. |
| Search query | `filter=gguf`, optional `pipeline_tag`, `search`, `sort`, `direction=-1`, `limit` (default 30, max 100 via clamp, `:20-24`), `expand[]` = author, downloads, likes, lastModified, gated, tags, pipeline_tag (`:329-337`). **`gguf` is not in `expand[]`**, so the app never receives the ~6 KB/item `chat_template` the issue measured. Cursor taken from the `Link` header (`:239-246`). |
| Search UI | `SEARCH_DEBOUNCE_MS = 300` (`ui/src/lib/stores/explore.svelte.ts:17`), timer reset on every `setQuery` (`:79-84`), **no minimum length**, an empty query also searches. In-flight requests are not cancelled: a generation counter only discards stale results (`:98-120`), so every superseded request still hits HF. Page size 30 (`:18`). Sort or task change searches immediately (`:86-97`). |
| N+1 `/tree` | `ModelCard.svelte:36-38` calls `ratings.request` when a card enters the viewport; `ratings.svelte.ts` runs at most 4 `quick_rating` calls at once and never retries on its own. `quick_rating` (`catalog/mod.rs:414-451`) reads `details:{repo}` from cache; on a miss it calls `list_quants` (one `/tree/main?recursive=true`, up to 5 pages) cached under a **separate** key `tree:{repo}`. Opening the card later calls `core_details`, which does `model_info` **and a second `/tree`** under `details:{repo}` (`mod.rs:231-257`): the tree is fetched twice for a repo that is rated then opened. Ratings are requested only for cards that scroll into view, unless the "needs ratings" filter/sort is active (`explore.svelte.ts:48`, `:99-103`), which requests all loaded items. |
| Tree pagination | Follows `Link rel=next` up to `MAX_TREE_PAGES = 5` (`hf_client.rs:31`, `:268-300`); silently truncates after 5 pages. |
| GGUF header reads | `RangeReader` (blocking reqwest, default redirects) reads 2 MiB chunks, up to 32 MiB total, each chunk a **separate `Range` GET on `/resolve/main/...`** that is redirected again (`gguf/range_reader.rs:11-13`, `:84-95`): up to 16 resolver hits + 16 CDN hits per header read. Result cached forever. |
| Download transfer | One connection per file, no parallel ranges (`download/engine.rs:335-348`); up to 3 concurrent jobs (`download/mod.rs:42`). Client: 15 s connect, 30 s read timeout, default redirects (`mod.rs:175-178`). Every attempt starts from `{base}/{repo}/resolve/main/{path}` (so signed URLs are re-resolved), with `Range: bytes=offset-` and a bearer token. No HEAD, no `X-Linked-Size`/`X-Repo-Commit` check, no size threshold detection (no mention of 50 GB anywhere in `download/`). Integrity: streaming SHA-256 against `lfs.oid` of the tree; mismatch deletes the part (`engine.rs:298-306`). Over-long bodies are a protocol error (`:407-411`). |
| Auth on redirect | The code comments rely on reqwest dropping `Authorization` cross-host (`engine.rs:339`, `range_reader.rs:43-44`). Verified, see D8. |
| Serde strictness (search) | `RawModel` (`hf_client.rs:~505-523`): `id`/`modelId`/`author`/`lastModified`/`createdAt`/`pipeline_tag` are `Option`; `downloads`, `likes` are `u64` with `#[serde(default)]` (missing OK, **explicit `null` would fail the whole page**); `tags` `Vec<String>` default; `gated` is `serde_json::Value` (tolerant: bool or `"auto"`/`"manual"` strings, `is_gated`, `:535-541`). An item with neither `id` nor `modelId` is silently dropped. `trendingScore` is never deserialized (sorting is server-side). One malformed item fails the whole page (`Vec<RawModel>`, `:545-549`). |
| Serde strictness (model_info) | Flattened `RawModel` + `cardData: Option<Value>` + `gguf: Option<RawGguf>` with all-`Option` fields (`:566-585`). `base_model` handled as string or array in `cardData`, otherwise from `base_model:` tags (`:600-611`): tolerant. `license` from `cardData.license` string only (an array would be ignored, then falls back to the `license:` tag). `sha` ignored. |
| Serde strictness (tree) | Per entry: `type: String` and `path: String` **required**, `size` default 0, `lfs: Option<{oid: String}>` where `oid` is **required inside `lfs`** (`:668-685`). Any entry without `type` or `path`, or an `lfs` object without `oid`, returns `HfError::Parse` for the whole listing. `xetHash` is ignored. Entries are skipped unless `.gguf`, non-auxiliary and with a parseable quant. |
| Split GGUF | `parse_split` grouping by quant and shard set; the total of all shards is the variant size (`:700-715`). |

## D8. Does the locked reqwest strip `Authorization` on a cross-host redirect?

Date: 2026-12-18. Evidence: `crates/nido-core/tests/reqwest_redirect_auth.rs` (5 tests, all pass,
two local wiremock servers on 127.0.0.1, redirect to `localhost:<port>`).

Answer: **Yes, for reqwest 0.13.5 with the default redirect policy.**
- Async client built exactly like `DownloadManager` (connect/read timeouts, default policy): on a
  302 from `127.0.0.1:A` to `localhost:B` the final server receives **no** `Authorization`, and
  `Range: bytes=5-` is **kept**.
- Same host name but different port is also treated as a different origin: header dropped.
- Same origin (same host and port): header kept.
- Blocking client as used by `RangeReader` (header value marked sensitive): header dropped,
  `Range` kept.
- With `redirect::Policy::none()` the 302 is returned untouched (Location readable, nothing
  fetched); a manual second hop sends only what the caller adds, so no token reaches the CDN
  unless the code adds it.
- Not tested: the real `huggingface.co` to CDN hop (no real traffic allowed here). The mechanism
  depends only on host/port difference, and the real CDN hosts differ from `huggingface.co`.
- Consequence: the current code does not leak the token to the CDN; it also means a same-origin
  redirect (e.g. `huggingface.co` internal) keeps the token, which is desirable. The test pins
  this so a reqwest upgrade that changes it fails CI.

## B10. Cost of the Recommended screen

Date: 2026-12-18. Method: `nido-cli recommend --db <scratch> --base-url http://127.0.0.1:18765`
(same `CatalogService::recommendations` as the app) against `scripts/hf-audit-counting-stub.py`,
which serves the recorded fixtures for any repo id and counts requests. The search stub returns 40
distinct non-gated, non-seed repos (the real list may overlap the seeds, which lowers the count).
Seed file: 11 general + 4 coding + 10 small_fast + 3 reasoning = 28 unique repos.

| Run | search | model_info | tree | Total |
|---|---|---|---|---|
| Cold cache (first open) | 1 (`limit=40`) | 40 | 40 | **81** |
| Warm cache (second open, within TTLs) | 0 | 0 | 0 | **0** |

- Per repo the call is `core_details` = `model_info` + `/tree/main?recursive=true` (in parallel);
  no README, no GGUF header read (estimates use `~` approximate metadata), unless metadata was
  cached earlier. Pool = 28 seeds + up to 12 "most downloaded" extras = up to 40 repos.
- Lower bound if the top-40 list yields no extras: 1 + 28 x 2 = **57**. Upper bound 81. Tree
  repos with more than one page add calls (not simulated). The issue's "~40 calls" estimate is
  **contradicted**: it is about 57 to 81, i.e. 11 % to 16 % of the 500-call anonymous window in one
  burst (4 in flight at a time, `MAX_CONCURRENT_REQUESTS`).
- Warm: 0 calls inside 6 h (search) and 24 h (details). After 6 h the search call alone is
  refetched; after 24 h all 80 detail calls are refetched together because they share one TTL
  and all expire at the same time (synchronized expiry burst).
- Whether one list call can replace the 40 `model_info` calls cannot be answered here (needs a
  real `expand[]` capture; see the network part of the audit). The `/tree` half cannot be
  replaced by list data today (sizes/`lfs.oid` come only from `/tree`).
- Limits of the measurement: stubbed HTTP, same code path and same call kinds; the exact count
  with real data depends on the real "top downloads" overlap with the seeds.

## C2. HTTP 402 / `EgressLimitReached`

Date: 2026-12-18. **Documentation-based, not captured.** Source read: official
`huggingface_hub` (`src/huggingface_hub/utils/_http.py`, `errors.py`, `main` branch, fetched
2026-12-18). Cannot be provoked on purpose.

- Client maps `X-Error-Code: EgressLimitReached` to `EgressLimitError` (subclass of
  `HfHubHTTPError`), message pattern `"<status> Client Error." ... "Egress limit reached for url:
  <url>."`. The class docstring shows the example as `402 Client Error`, documented as raised when
  "the account reached its egress (download) allowance". The status 402 itself is not special-cased:
  dispatch is on the `X-Error-Code` header; `X-Error-Message` carries the human text.
- Other codes dispatched there: `RepoNotFound`, `RevisionNotFound`, `EntryNotFound`, `GatedRepo`.
- Body shape and extra headers of a real 402: not documented in the client; unverified.
- Retry advice: the official client's retry set is `(408, 429, 500, 502, 503, 504)`, **402 is not
  retried**. An egress allowance does not recover within seconds, so Nido should treat 402 as
  non-retryable and show a dedicated message (account egress quota reached; wait or upgrade).
- Reference for rate limits too: the client parses the `ratelimit` / `ratelimit-policy` headers,
  on 429 with remaining == 0 waits `reset_in_seconds + 1` s, falls back to `Retry-After`
  (seconds form only), defaults `max_retries=5`, `base_wait_time=1`, `max_wait_time=8`. This
  matches the issue's recommendation (`t + 1 s`).
- Current Nido behaviour: catalog 402 becomes `Status(402)` shown as "Unexpected Hugging Face
  response" (NetworkUnavailable); download 402 is non-retryable but shows the generic "The
  download failed".

## Files

- `crates/nido-core/tests/reqwest_redirect_auth.rs`
- `scripts/hf-audit-counting-stub.py`
- `docs/hf-audit-parts/code.md`
