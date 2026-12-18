#!/usr/bin/env bash
# Regenerates crates/nido-core/src/catalog/recommend_snapshot.json from the real Hugging Face
# API (anonymous, one repository at a time: 2 calls each, ~0.5 s apart). Capture tool only:
# tests never run it and never touch the network. Output holds public repository metadata
# (no token, no signed URL, no IP). Uses a throw-away cache database.
set -euo pipefail
cd "$(dirname "$0")/.."
unset HF_TOKEN
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cargo run -q -p nido-cli -- snapshot \
  --out crates/nido-core/src/catalog/recommend_snapshot.json \
  --date "$(date -u +%F)" --db "$tmp/catalog.db" --spacing-ms "${SPACING_MS:-500}"
