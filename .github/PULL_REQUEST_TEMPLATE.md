## What and why

<!-- What does this change, and why? Link the issue if there is one. -->

## Checks

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `pnpm -C ui lint`, `pnpm -C ui check`, `pnpm -C ui test`
- [ ] Commits follow [Conventional Commits](https://www.conventionalcommits.org/)
- [ ] User-facing strings go through `en.json`; colors, radii, spacing and durations use design
      tokens; animations use `ui/src/lib/motion` and degrade to a fade with Reduce motion
- [ ] New dependencies are justified below and their license is compatible (MIT, Apache-2.0,
      BSD, ISC, MPL-2.0, ...)

## Screenshots

<!-- For UI changes: before / after, light and dark. -->

## Unsafe

<!--
Required ONLY if this PR adds `unsafe` code (see CLAUDE.md: unsafe is not allowed unless audited
and justified). For each occurrence: where it is, why it is needed, why safe alternatives do not
work, the invariants it relies on, and the audit you did. Write "None" otherwise.
-->

None.
