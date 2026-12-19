# Contributing to Nido

Thanks for your interest! Please read [CLAUDE.md](CLAUDE.md) (project rules and conventions)
before opening a pull request, and follow the [Code of Conduct](CODE_OF_CONDUCT.md). To report a
security problem, see [SECURITY.md](SECURITY.md) instead of opening an issue.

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

On Windows x64, install Git, CMake, Visual Studio C++ build tools, and the Vulkan SDK
(including `glslc`). Set `VULKAN_SDK` to the SDK installation and run in PowerShell:

```powershell
./scripts/build-llama-server.ps1
```

This builds the pinned llama.cpp tag with Vulkan and places the executable at
`src-tauri/binaries/llama-server-x86_64-pc-windows-msvc.exe`. Build the Windows
installer with `pnpm tauri build --bundles nsis`.

## Checks

All of these must pass before a pull request is ready:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -C ui lint
pnpm -C ui check
pnpm -C ui test
cargo deny check   # licenses, sources and security advisories of Rust dependencies
```

## No `unsafe` code

Do not add `unsafe` unless it has been audited and justified (no safe alternative, invariants
documented in a `// SAFETY:` comment). A pull request that adds `unsafe` must fill in the
**Unsafe** section of the pull request template.

## Dependencies

Prefer the dependencies already in use and justify any new one in the pull request. Its license
must be compatible with MIT OR Apache-2.0 (permissive licenses, or MPL-2.0); `cargo deny check`
enforces this for Rust crates.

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

Contributions are licensed under MIT OR Apache-2.0, as the rest of the project (inbound =
outbound): by submitting a pull request you agree that your contribution is dual-licensed
under those terms. The Nido name and logo are not covered, see the README.
