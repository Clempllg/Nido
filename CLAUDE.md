# Nido — Guide for Claude Code

Nido is an open-source macOS (Apple Silicon) desktop app to discover, download, and chat
with local LLMs. It rates every model for the user's Mac (Good / Fair / Poor / Won't fit)
before download. Stack: Tauri 2 + SvelteKit/Svelte 5 (`ui/`) + Rust core (`crates/nido-core`)
+ llama-server sidecar.

**`docs/SPEC.md` is the source of truth.** Read the relevant sections before every task.
If the code and the spec disagree, or the spec is ambiguous, ask before guessing.
Items listed under "Open questions" (SPEC §15) must be confirmed with the maintainer.

## Rules

- **English only**: UI text, identifiers, comments, docs, commit messages.
- **Work one milestone at a time** (SPEC §12). Do not start the next milestone unless asked.
  At the end of a milestone, report each acceptance criterion as done / not done.
- `nido-core` must never depend on Tauri. `src-tauri` stays a thin adapter.
- No SQL outside `nido-core/src/storage`.
- Frontend:
  - Svelte 5 runes only; shared state in `ui/src/lib/stores/*.svelte.ts`.
  - Call the backend only through `ui/src/lib/api`.
  - Animations only through `ui/src/lib/motion` (never import `svelte/transition` in
    components); every animation must degrade to a short fade when Reduce motion is on.
  - User-facing strings only in `ui/src/lib/i18n/en.json` via `t()`.
  - Colors, radii, spacing, durations only through design tokens.
- Prefer the dependencies listed in SPEC §2. Justify any new dependency in the summary.
- **No `unsafe`.** Never add `unsafe` code (blocks, fns, impls, traits) unless an audit has
  been done and a valid justification exists (no safe alternative, invariants documented in
  a `// SAFETY:` comment). Any PR that adds `unsafe` MUST contain a dedicated **Unsafe**
  section describing each occurrence: where, why it is needed, why safe alternatives don't
  work, the invariants relied upon, and the audit performed. Prefer safe crates over
  hand-written `unsafe`.
- Never store or log the Hugging Face token outside the macOS Keychain.
- Verify external API shapes (Hugging Face, llama-server flags) against real responses or
  `--help` output; record HF responses as test fixtures.

## Commands

```bash
# Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p nido-cli -- hardware

# Frontend
pnpm -C ui lint
pnpm -C ui check
pnpm -C ui test

# App
pnpm tauri dev
```

Run all checks above before reporting a task as done.

## Git

Conventional Commits (`feat(core): add GGUF metadata parser`). Small, focused commits, each
one building on its own.

- **Until 1.0:** every feature lives on its own `feat/*` branch (created from `main`) and is
  merged directly into `main` with `--no-ff` once all checks pass. M0–M3 were merged this
  way (`feat/bootstrap`, `feat/core`, `feat/app-shell`, `feat/marketplace`).
- **After 1.0:** `develop` becomes the integration branch. Features branch from `develop`
  as `feat/*` (or `fix/*`), merge back into `develop` with `--no-ff`, and `develop` is merged
  into `main` for releases. `develop` already exists; keep it equal to `main` until 1.0.
