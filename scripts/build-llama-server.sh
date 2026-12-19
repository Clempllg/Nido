#!/usr/bin/env bash
# Builds the llama-server sidecar (Metal, static libraries, embedded Metal shaders) from the
# llama.cpp tag pinned in `llama.cpp.version` and installs it as the Tauri external binary.
#
# Requirements: Xcode command line tools, cmake, git (Apple Silicon macOS).
# Output: src-tauri/binaries/llama-server-aarch64-apple-darwin (gitignored).
#
# Usage: scripts/build-llama-server.sh [--clean]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TAG="$(tr -d '[:space:]' < "$ROOT/llama.cpp.version")"
TARGET="aarch64-apple-darwin"
WORK="${NIDO_LLAMA_WORKDIR:-$ROOT/target/llama.cpp}"
OUT="$ROOT/src-tauri/binaries/llama-server-$TARGET"

if [[ "$(uname -s)-$(uname -m)" != "Darwin-arm64" ]]; then
  echo "error: this script builds for Apple Silicon macOS only" >&2
  exit 1
fi
for tool in git cmake; do
  command -v "$tool" >/dev/null || { echo "error: $tool is required" >&2; exit 1; }
done

if [[ "${1:-}" == "--clean" ]]; then rm -rf "$WORK"; fi

if [[ ! -d "$WORK/.git" ]]; then
  mkdir -p "$WORK"
  git init -q "$WORK"
  git -C "$WORK" remote add origin https://github.com/ggml-org/llama.cpp.git
fi
git -C "$WORK" fetch -q --depth 1 origin "refs/tags/$TAG:refs/tags/$TAG"
git -C "$WORK" checkout -q --force "tags/$TAG"

cmake -S "$WORK" -B "$WORK/build" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
  -DCMAKE_OSX_ARCHITECTURES=arm64 \
  -DBUILD_SHARED_LIBS=OFF \
  -DGGML_METAL=ON \
  -DGGML_METAL_EMBED_LIBRARY=ON \
  -DGGML_NATIVE=OFF \
  -DLLAMA_OPENSSL=OFF \
  -DLLAMA_BUILD_TESTS=OFF \
  -DLLAMA_BUILD_EXAMPLES=OFF \
  -DLLAMA_BUILD_SERVER=ON
cmake --build "$WORK/build" --config Release --target llama-server -j "$(sysctl -n hw.ncpu)"

mkdir -p "$(dirname "$OUT")"
cp "$WORK/build/bin/llama-server" "$OUT"
chmod +x "$OUT"
echo "Built llama.cpp $TAG -> $OUT"
"$OUT" --version 2>&1 | head -3
