#!/usr/bin/env bash
# Replays a small, polite subset of the Hugging Face audit captures to detect API drift.
# Anonymous by default. Reads HF_TOKEN from the environment only (never printed, never saved).
# Usage: scripts/hf-audit.sh [output-dir]   (default: a fresh temp dir)
set -euo pipefail

BASE="${HF_BASE:-https://huggingface.co}"
REPO="${HF_AUDIT_REPO:-bartowski/Qwen2.5-7B-Instruct-GGUF}"
FILE="${HF_AUDIT_FILE:-Qwen2.5-7B-Instruct-Q4_K_M.gguf}"
OUT="${1:-$(mktemp -d)}"
mkdir -p "$OUT"

curl_args=(--disable -sS --max-time 25)
if [[ -n "${HF_TOKEN:-}" ]]; then
  curl_args+=(-H "Authorization: Bearer ${HF_TOKEN}")
fi

# Drop the Location query string (signed URL) and any authorization echo.
mask() { sed -E 's/^(location: [^?]*)\?.*/\1?MASKED/I; /^authorization:/Id'; }

cap() { # name, curl args...
  local name="$1"; shift
  local body="$OUT/$name.body"
  if [[ "$1" == --discard-body ]]; then
    body=/dev/null
    shift
  fi
  if ! curl "${curl_args[@]}" \
    -D - -o "$body" "$@" | mask > "$OUT/$name.headers"; then
    echo "Incomplete curl transfer for $name; see the captured status and headers." >&2
  fi
  grep -iE '^(HTTP/|ratelimit|x-error|x-linked|x-repo-commit|location|content-range)' "$OUT/$name.headers" | tr -d '\r' || true
  echo "--- $name"
  sleep 2
}

cap list_app_fields -H 'Accept-Encoding: gzip' \
  "$BASE/api/models?filter=gguf&limit=30&sort=trendingScore&direction=-1&expand[]=author&expand[]=downloads&expand[]=likes&expand[]=lastModified&expand[]=gated&expand[]=tags&expand[]=pipeline_tag"
cap list_with_gguf -H 'Accept-Encoding: gzip' "$BASE/api/models?filter=gguf&limit=2&expand[]=gguf"
cap model_info_blobs "$BASE/api/models/$REPO?blobs=true"
cap tree "$BASE/api/models/$REPO/tree/main"
cap resolve_first_hop --discard-body -I "$BASE/$REPO/resolve/main/$FILE"
cap raw_readme --discard-body -I "$BASE/$REPO/raw/main/README.md"
cap unknown_repo "$BASE/api/models/nido-audit-nonexistent/nope"
cap bad_revision --discard-body -I "$BASE/$REPO/resolve/nonexistent-rev/$FILE"

# D5 needs one resolver request and at most one byte from the CDN. Abort if the
# server ignores Range so the replay cannot download the 65 GB file.
cap d5_large_file --discard-body --location --max-redirs 1 --proto-redir '=https' \
  --range 0-0 --max-filesize 1 "$BASE/unsloth/gpt-oss-120b-GGUF/resolve/main/gpt-oss-120b-F16.gguf"

echo "Captures in $OUT. Compare status codes, ratelimit policy, x-error-code and payload sizes with docs/hf-api-audit.md."
