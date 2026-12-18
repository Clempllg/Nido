# Nido

Discover, download, and chat with local LLMs on your Mac. Nido tells you how well every
model will run on your machine (Good / Fair / Poor / Won't fit) before you download it.

> Status: early development (bootstrap). Not usable yet. See [docs/SPEC.md](docs/SPEC.md).

## Requirements

- Apple Silicon Mac, macOS 13 or later

## Build from source

Prerequisites: Rust (stable, see `rust-toolchain.toml`), Node.js 22+, pnpm.

```bash
pnpm install
pnpm tauri dev
```

## Checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -C ui lint
pnpm -C ui check
pnpm -C ui test
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
