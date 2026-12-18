# Hugging Face API captures (tables A, B, C1 of issue #11)

All captures are anonymous (no `HF_TOKEN` was available), taken from a dev Mac on
2026-12-18 (UTC) with `curl -sS -D <name>.headers -o <name>.body <url>`. Query
strings of `Location` headers are masked (`?MASKED`) and the caller IP in the 429
body is masked (`MASKED_IP`). Base URL: `https://huggingface.co`. `R` is
`bartowski/Qwen2.5-7B-Instruct-GGUF`. `HEAD` captures (`-I`) have headers only.

| Fixture | Request |
|---|---|
| `a1_search`, `a1_search_head` | `GET`/`HEAD /api/models?filter=gguf&limit=1` |
| `a1_model_info` | `GET /api/models/R` |
| `a1_tree` | `GET /api/models/R/tree/main` |
| `a1_raw` | `GET /R/raw/main/README.md` |
| `a1_resolve_head`, `a1_resolve_gguf` | `HEAD /R/resolve/main/README.md` and `.../Qwen2.5-7B-Instruct-Q2_K.gguf` (no redirect followed) |
| `a2_429.*`, `a2_burst.log` | one sequential burst of `GET /api/models?filter=gguf&limit=1` until the first 429 (500th call of the window); log = `n time status ratelimit` |
| `a3_series.txt`, `a3_after_reset.*` | same call every 15 s (8 times), then after the window ended |
| `b1_baseline` | `/api/models?filter=gguf&limit=2` (no expand) |
| `b1_<field>` | same plus one `expand[]=<field>` (`gguf`, `sha`, `siblings`, `downloads`, `likes`, `tags`, `gated`, `lastModified`, `pipeline_tag`, `library_name`) |
| `b1_app_page30` | `?filter=gguf&sort=trendingScore&direction=-1&limit=30` + the 7 `expand[]` fields the app sends |
| `b1_app_page30_gguf` / `b1_gguf_page30` | same, plus `expand[]=gguf` / only `expand[]=gguf` |
| `b2_*` | `?filter=gguf&sort=trendingScore&direction=-1&limit=3&expand[]=<x>` for `gguf.total`, `gguf[total]`, `safetensors`, `config`, `cardData`, `createdAt`, `trendingScore`, `usedStorage`, `numParameters`, `baseModels`, `disabled`, `private`, `bogusfield`; `b2_numparams_filter` (`num_parameters=min:0,max:8B`), `b2_sort_numparams` (`sort=num_parameters`), `b2_full_gguf_true` (`full=true`) |
| `b3_models_limit1001.*` | `/api/models?filter=gguf&limit=1001` (headers + item count only; limit=1000 body is 601 KB) |
| `b3_tree_limit1001.*` | `/api/models/R/tree/main?limit=1001` -> 400 |
| `b4_compression.txt`, `b4_modelinfo_gzip.headers` | `Accept-Encoding` identity/gzip/br/zstd on the 30-item `gguf` list |
| `b5_blobs` | `GET /api/models/R?blobs=true` |
| `b6_kimi_page{1,2,3}` | `/api/models/unsloth/Kimi-K2-Instruct-GGUF/tree/main?recursive=true&limit=150` and its `Link` cursors |
| `b6_renamed_repo_tree` | tree of `ggml-org/models` (renamed, 307) |
| `b8_top_downloads`, `b8_top_trending` | `?filter=gguf&sort=downloads|trendingScore&direction=-1&limit=100` + expand of author, downloads, likes, lastModified, gated, tags, pipeline_tag, library_name, cardData, baseModels |
| `b9_kimi_modelinfo` | `GET /api/models/unsloth/Kimi-K2-Instruct-GGUF` |
| `c1_*` | errors: unknown repo (`nido-audit-nonexistent/does-not-exist-gguf`, `bartowski/does-not-exist-gguf`), unknown revision (`nonexistent-rev-123`), missing entry, gated repo `meta-llama/Llama-3.2-1B` without access, invalid token (`Authorization: Bearer hf_invalid`) on a public repo / unknown repo / `/api/whoami-v2`, anonymous `/api/whoami-v2` |

Not captured: authenticated runs (A6, unknown repo with a valid token), disabled repo
(none found), tree with more than 1000 entries (no such GGUF repo found).
