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
`feat(core): add GGUF metadata parser`. Use a `feat/*`, `fix/*` or `docs/*`
branch per change, small focused commits. Everything (code, comments, docs, commits) is in English.

## Adding a chip to the chip table

Good first issue. Memory bandwidth per chip lives in `crates/nido-core/src/hardware/chip_table.rs`;
the sourced values are listed in [docs/chip-table.md](docs/chip-table.md).

1. Find the figure in Apple's official tech specs (or newsroom release) and note the URL.
2. Add a row to `docs/chip-table.md` with the value (GB/s), the status and that source.
3. Add the match arm in `memory_bandwidth_gbps` in `chip_table.rs` (use the GPU core count
   when Apple ships binned variants with different bandwidth).
4. Add a unit test for the new chip next to the existing ones.
5. Run the checks above and open a pull request linking the source.

Do not guess a value: if Apple does not document it, leave the lookup returning `None`.

## Licensing

Contributions are licensed under MIT OR Apache-2.0, as the rest of the project.
