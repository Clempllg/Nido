# Hugging Face download-path captures (audit issue #11, Table D and A5)

All captured on 2026-12-18 (UTC), anonymous (no token), from one IP in Europe (CDN pop `aws-eu-west-3`).
Every `Location` query string (signed URL, `xip=` user identifier, `Policy`, `Signature`) is replaced by `?<masked>`.
Headers were captured with `curl -D`; the first hop of `/resolve/` was always requested WITHOUT `-L`.
Short names: `Q05` = `Qwen/Qwen2.5-0.5B-Instruct-GGUF`, `Q7` = `Qwen/Qwen2.5-7B-Instruct-GGUF`, `OSS` = `unsloth/gpt-oss-120b-GGUF`.
`$LOC` is the unmasked `Location` of the preceding first hop, used immediately, never saved.

| Fixture | Command | Time (UTC) |
|---|---|---|
| d1_resolve_head.headers.txt | `curl -sI https://huggingface.co/Q05/resolve/main/qwen2.5-0.5b-instruct-q2_k.gguf` | 18:09:23 |
| d1_resolve_range0.headers.txt | `curl -s -D- -o /dev/null -r 0-0 <same URL>` | 18:09:23 |
| d2_cdn_expired_expires.* | `curl -s -D- -r 0-0 "$LOC"` with `Expires=` rewritten to 1700000000 | 18:09:50 |
| d2_cdn_bad_signature.* | same, with `Signature=AAAA` | 18:09:50 |
| d3_cdn_range_1000-1999 / open_end / suffix4 / out_of_bounds | `curl -s -D- -o /dev/null -r <range> "$LOC"` (`1000-1999`, `415182600-`, `-4`, `500000000-` on a 415182688 byte file) | 18:09:30 |
| d3_cdn_multirange | `curl -s -D- -r 0-3,10-13 "$LOC"` (also `Range: bytes=0-3, 10-13` and three ranges: all 416) | 18:09:30 |
| d4_tree_qwen2.5-0.5b-gguf.json (+ .headers) | `curl -s https://huggingface.co/api/models/Qwen/Qwen2.5-0.5B-Instruct-GGUF/tree/main` | 18:09:17 |
| d5_resolve_head_65GB / d5_resolve_range0_65GB (+ body) | `curl -sI` and `curl -s -r 0-0 https://huggingface.co/OSS/resolve/main/gpt-oss-120b-F16.gguf` (65,369,017,728 bytes), no `-L` | 18:10:42 |
| d5_cdn_head_65GB / d5_cdn_range0_65GB | `curl -sI "$LOC"` and `curl -s -r 0-0 "$LOC"` | 18:10:47 |
| d6_resolve_part2 / d6_cdn_part2 | `curl -s -D- -o part2.gguf "$LOC"` for `Q7/resolve/main/qwen2.5-7b-instruct-q4_0-00002-of-00002.gguf` (448,162,496 bytes, 200, sha256 equals `lfs.oid`) | 18:11 |
| d6_tree_qwen2.5-7b-split_parts.json | `curl -s https://huggingface.co/api/models/Q7/tree/main`, filtered to `-of-` files | 18:10 |
| d9_resolve_fp16_part1 | first hop for `qwen2.5-7b-instruct-fp16-00001-of-00004.gguf` (3,951,521,376 bytes) used for the throughput test | 18:12 |

Throughput (D9) and the A5 counter comparison are numbers only, see `docs/hf-audit-parts/download.md`.
Downloaded bytes were deleted after verification.
