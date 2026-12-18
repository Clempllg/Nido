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

auth=()
if [[ -n "${HF_TOKEN:-}" ]]; then
  auth=(-H "Authorization: Bearer ${HF_TOKEN}")
fi

# Drop the Location query string (signed URL) and any authorization echo.
mask() { sed -E 's/^(location: [^?]*)\?.*/\1?MASKED/I; /^authorization:/Id'; }

cap() { # name, curl args...
  local name="$1"; shift
  curl -sS "${auth[@]}" -D "$OUT/$name.headers.raw" -o "$OUT/$name.body" "$@" || true
  mask < "$OUT/$name.headers.raw" > "$OUT/$name.headers"
  rm -f "$OUT/$name.headers.raw"
  grep -iE '^(HTTP/|ratelimit|x-error|x-linked|x-repo-commit|location)' "$OUT/$name.headers" | tr -d '\r' || true
  echo "--- $name"
  sleep 2
}

cap list_app_fields -H 'Accept-Encoding: gzip' \
  "$BASE/api/models?filter=gguf&limit=30&sort=trendingScore&direction=-1&expand[]=author&expand[]=downloads&expand[]=likes&expand[]=lastModified&expand[]=gated&expand[]=tags&expand[]=pipeline_tag"
cap list_with_gguf -H 'Accept-Encoding: gzip' "$BASE/api/models?filter=gguf&limit=2&expand[]=gguf"
cap model_info_blobs "$BASE/api/models/$REPO?blobs=true"
cap tree "$BASE/api/models/$REPO/tree/main"
cap resolve_first_hop -I "$BASE/$REPO/resolve/main/$FILE"
cap raw_readme -I "$BASE/$REPO/raw/main/README.md"
cap unknown_repo "$BASE/api/models/nido-audit-nonexistent/nope"
cap bad_revision -I "$BASE/$REPO/resolve/nonexistent-rev/$FILE"

echo "Captures in $OUT. Compare status codes, ratelimit policy, x-error-code and payload sizes with docs/hf-api-audit.md."
