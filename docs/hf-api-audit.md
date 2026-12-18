# Hugging Face API audit (issue #11)

Measured on 2026-12-18 (UTC), anonymous, from a dev Mac in Europe. No token was available
(`HF_TOKEN` unset), so every token-dependent row is "not verified: no token".

Detailed answers with evidence per row live in three parts; this page is the summary and the
fix list:

- [`hf-audit-parts/api.md`](hf-audit-parts/api.md): tables A, B, C1 (fixtures in `crates/nido-core/tests/fixtures/hf/api/`)
- [`hf-audit-parts/download.md`](hf-audit-parts/download.md): D1-D7, D9, A5 (fixtures in `.../hf/download/`)
- [`hf-audit-parts/code.md`](hf-audit-parts/code.md): current behaviour with `file:line`, D8, B10, C2

Fixtures contain no token, no signed query string and no IP. `scripts/hf-audit.sh` replays a
polite subset of the captures to detect drift.

## Numbers to plan around

| Item | Measured |
|---|---|
| `api` bucket (list, `model_info`, `/tree`) | 500 calls / 300 s, fixed window, per IP (anonymous). `whoami-v2` has its own bucket, q=10000 |
| `resolvers` bucket (`/resolve/`, `/raw/`) | 3000 calls / 300 s, fixed window |
| CDN host after redirect | not counted, no `ratelimit` header |
| Real 429 | JSON `{"error": "...", "retryAfter": 151}`, `Retry-After` = `t`, `ratelimit r=0`, **no `X-Error-Code`** |
| Window | fixed, starts at first call after expiry, `r` never refills mid-window; wait exactly `t` |
| 30-card page, app's 7 fields | 17.4 KB; with `expand[]=gguf` 264 KB (72 KB gzip) |
| Recommended screen, cold cache | 57 to 81 calls (not ~40), 0 when warm |
| Signed CDN URL | 3600 s, 403 when expired |
| Single GGUF 65.4 GB | no 400: 302, then CDN 200/206 |
| Throughput | 1 connection 72-91 MB/s; 4 connections 93 MB/s total (no gain on this link) |

## Status per row

| Row | Status | One-line answer |
|---|---|---|
| A1 | answered | two buckets, `api` 500 and `resolvers` 3000, window 300 s; HEAD counts like GET |
| A2 | answered | 500th call is 429, JSON body, `Retry-After`, no `X-Error-Code`; no extra penalty afterwards |
| A3 | answered | fixed window, `t` counts down 1 per second |
| A4 | answered | `/raw/` counts in `resolvers` |
| A5 | answered | CDN requests are not counted |
| A6 | not verified: no token | side note: an invalid token gets its own fresh `api` bucket |
| B1 | answered | `expand[]` is a real projection; `gguf` costs ~8.2 KB/item, `siblings` is huge |
| B2 | answered | `chat_template` is not avoidable, `gguf` is all-or-nothing, sub-fields give 400 |
| B3 | answered | list `limit` clamps silently to 1000; `/tree` 400 above 1000 |
| B4 | answered | only gzip; the app's `reqwest` has no `gzip` feature, so it downloads identity |
| B5 | answered | `?blobs=true` gives `lfs.sha256` (not `oid`), 11 KB, no `xetHash` |
| B6 | partly | cursor via `Link`, stable order; above 1000 entries not verified (no repo found) |
| B7 | answered | every LFS file has both `lfs.oid` and `xetHash` (389/389) |
| B8 | answered | `gated` is `false`/`"auto"`/`"manual"`; `pipeline_tag` missing ~10 %; `trendingScore` int or float; `base_model` string or list |
| B9 | answered | `totalFileSize` is the largest GGUF (shard set), not a repo total |
| B10 | answered (stubbed HTTP) | 57-81 calls cold; whether one list call can replace the `model_info` calls is unanswered |
| C1 | partly | unknown repo anonymous is 401 without code; unknown repo with token and disabled repo not verified |
| C2 | documentation only | `X-Error-Code: EgressLimitReached`, 402, not retried by the official client; real body unverified |
| D1 | answered | 302 (not 307), `x-linked-size/etag`, `x-repo-commit`, `x-xet-hash`, CDN host `us.aws.cdn.hf.co` |
| D2 | partly | lifetime 3600 s; expiry behaviour (403) tested on a tampered URL, not after a real hour |
| D3 | answered | 206 + `Content-Range`; 416 beyond EOF; multi-range is 416 |
| D4 | answered | `X-Linked-ETag` = sha256 = `lfs.oid`; CDN `etag` is the xet hash |
| D5 | answered, contradicts the issue | no 400 at 65.4 GB; 50 GB vs 50 GiB threshold could not be determined (none observed) |
| D6 | answered | a split part downloads normally, sha256 matches |
| D7 | documentation only | GET and HEAD each count; a Range GET is a GET |
| D8 | answered | reqwest 0.13.5 strips `Authorization` cross-host and cross-port, keeps `Range` |
| D9 | answered | one connection already saturates this link |

## Claims in the issue: confirmed or contradicted

Confirmed: 500 calls / 5 min anonymous; separate 3000 bucket for `/resolve/`; `ratelimit` headers on every response; `expand[]=gguf` is heavy (about 8.2 KB per item, a little above the 6 KB estimate); `/resolve/` signed URLs; `X-Error-Code` for `GatedRepo`, `RevisionNotFound`, `EntryNotFound`.

Contradicted or corrected:

1. **~190 KB per page**: it is 250-264 KB, but the app does not request `gguf` in search, so the app's real page is 17.4 KB.
2. **Recommended screen ~40 calls**: 57 to 81.
3. **HTTP 400 above ~50 GB**: not reproduced on 2026-12-18.
4. **429 carries an `X-Error-Code`**: it does not.
5. **Unknown repo gives `RepoNotFound`**: anonymously it is 401 `Invalid username or password.` with no code.
6. **Unknown `expand[]` names are harmless**: they fail the whole request with 400.
7. **Redirect is 302 or 307**: 302 on `/resolve/` (a renamed repo's `/tree` gives 307).
8. **`totalFileSize` as repo size**: it is the largest GGUF.
9. **1000 calls with a token**: unconfirmed.

## Recommended fixes (ranked by impact / effort)

| # | Fix | Impact | Effort | Measurements say |
|---|---|---|---|---|
| 1 | Remove the per-card `/tree` N+1 (rate from `gguf.total` + quant label, tree on open). Also stop fetching `/tree` twice for a rated-then-opened repo (`tree:` vs `details:` keys) | high | medium | **Confirmed.** Each card costs a call and the cache duplicates it. Note `gguf.total` needs `expand[]=gguf` (264 KB/page), so prefer `?blobs=true` on open or gzip. Search without `gguf` is only 17 KB |
| 2 | Enable gzip in `reqwest` (`gzip` feature) | high | very low | **New finding.** -73 % on the list, -52 % on `model_info`, free |
| 3 | Parse `RateLimit` / `Retry-After` and keep a per-bucket blocked-until state; on 429 wait `t` (+1 s, jitter), never burn the 4 current retries | high | medium | **Confirmed.** Current back-off totals ~7.5-11 s against a window of up to 300 s, so retries are wasted requests. Wait exactly `t` (A3). Treat `api` and `resolvers` as separate buckets |
| 4 | Recommended screen: ship a snapshot, refresh slowly in the background within the remaining budget; jitter the 24 h TTL so entries do not expire together | high | medium | **Confirmed and worse than assumed**: 57-81 calls, 11-16 % of the window, and a synchronized 80-call burst every 24 h. `RECOMMENDATIONS_TTL_MS` is unused |
| 5 | Search: send once after thought (Enter or ~600 ms idle), minimum 3 characters, cancel the in-flight request, filter loaded cards locally while typing | medium | low-medium | **Confirmed.** Today: 300 ms debounce, no minimum, superseded requests still hit HF (generation counter only discards results) |
| 6 | Error mapping: dispatch on `X-Error-Code` (`GatedRepo`, `RevisionNotFound`, `EntryNotFound`, `EgressLimitReached`), then status. Map 429 by status + `Retry-After` (no code). Treat anonymous 401 on a repo that was just listed as "unavailable or private", not "bad token" | medium | low | **Partly contradicted**: 429 and anonymous unknown repo have no code |
| 7 | HTTP 402: dedicated non-retryable error and message | medium | low | Documentation only (official client); real body unverified. Keep the mapping defensive |
| 8 | Tolerant serde types: all optional, explicit `null` for `downloads`/`likes`, `trendingScore` as `f64`, `base_model` string or list, tree entries without `type` or `lfs.oid`, 40- or 64-char commit ids; no silent truncation after 5 tree pages | medium | low | **Confirmed**: three places fail a whole page today; `pipeline_tag` missing on ~10 %, `base_model` polymorphic |
| 9 | Pin the revision: read `sha` / `X-Repo-Commit`, use `/resolve/{sha}/...`, keep a sidecar (commit, size, sha256), re-resolve on every resume, on 403 from the CDN re-resolve instead of failing. Key caches by commit | medium | medium | **Confirmed.** `X-Repo-Commit` is on the first hop; the signed URL lasts 3600 s and then returns 403, so a resume must re-resolve (the code already does) |
| 10 | Large files: do **not** hard-block above 50 GB; at most warn and prefer a split variant when one exists. Keep a safety-net mapping for a future 400 | low | low | **Contradicted**: 65.4 GB single file served normally. Do not build the planned "too large for direct download" gate |
| 11 | GGUF header reads: use the `gguf` summary or `?blobs=true`; avoid HEAD before GET on `.gguf`; today one header read can be up to 16 Range GETs (16 resolver hits and 16 CDN hits) | medium | medium | **Confirmed in part**: reads and HEAD+GET each count as a download (documentation, D7); the current 2 MiB chunking multiplies resolver hits |
| 12 | 416 on an existing `.part`: check the hash instead of restarting from zero | low | low | Confirmed by code reading |
| 13 | Token UX: validate via `whoami-v2` (own bucket, q=10000), explain the quota and egress | low | low | Quota doubling **not verified** (no token); do not promise "1000" until measured |
| 14 | Parallel connections for downloads | none | - | **Not justified**: one connection saturated the link (D9) |
| 15 | Follow redirects on API calls (renamed repos answer 307); recurse in `/tree` for quant subdirectories | low | low | New findings (bartowski keeps big quants in subdirectories) |

## Unconfirmed

A6 and the 1000-with-token quota; unknown repo with a valid token; disabled repo; `/tree` above
1000 entries; real 402 body; natural expiry of a signed URL after one hour; 50 GB vs 50 GiB
threshold (none observed); a mid-file Range above 50 GB and legacy non-Xet LFS above 50 GB;
whether one list call can replace the 40 `model_info` calls on the Recommended screen; the real
`huggingface.co` to CDN hop for D8; empirical download counting for D7.

## Notes on the method

Several agents shared one IP, so the A2 burst also consumed the quota of the others for one
window; rate-limit readings during the A2 window are not representative. B10 was measured with
the app's own code path (`nido-cli recommend`) against a local counting stub that serves the
recorded fixtures, not against Hugging Face.
