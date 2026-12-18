# Contributing to Nido

Thanks for your interest! Please read [docs/SPEC.md](docs/SPEC.md) (the source of truth) and
[CLAUDE.md](CLAUDE.md) (project rules) before opening a pull request.

## Setup

- Apple Silicon Mac, macOS 13+
- Rust (stable; pinned by `rust-toolchain.toml`), Node.js 22+, pnpm

```bash
pnpm install
pnpm tauri dev
```

## Inference sidecar

Chatting needs the `llama-server` sidecar (llama.cpp, pinned in `llama.cpp.version`). Build it
once (requires Xcode command line tools, `cmake` and `git`):

```bash
scripts/build-llama-server.sh
```

The binary lands in `src-tauri/binaries/` (gitignored). Without it debug builds still compile,
but loading a model reports that the sidecar is missing. The real end-to-end runtime test is
ignored by default; see the docs at the top of `crates/nido-core/tests/real_runtime.rs`.

## Checks

All of these must pass before a pull request is ready:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -C ui lint
pnpm -C ui check
pnpm -C ui test
```

## Commit style

[Conventional Commits](https://www.conventionalcommits.org/), for example
`feat(core): add GGUF metadata parser`. One branch per milestone (`m1-core`, `m2-shell`, ...),
small focused commits. Everything (code, comments, docs, commits) is in English.

## Adding a chip to the chip table

A step-by-step guide will be added with the hardware module (milestone M1).

## Licensing

Contributions are licensed under MIT OR Apache-2.0, as the rest of the project.
