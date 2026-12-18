# Security policy

## Supported versions

Security fixes are made for the latest released version of Nido.

## Reporting a vulnerability

Please **do not open a public issue** for a security problem.

Report it privately through GitHub: open the repository's **Security** tab and choose
**Report a vulnerability** (private security advisory). Include:

- what you found and the impact you expect,
- steps or a proof of concept to reproduce it,
- the Nido version and macOS version.

You can expect an acknowledgement within a few days. Once a fix is available we publish a
security advisory and credit you if you wish.

## What is in scope

- The Nido app and its Rust core (`crates/`, `src-tauri/`) and UI (`ui/`).
- How Nido stores secrets: the Hugging Face token and provider API keys must only live in the
  macOS Keychain, never in the database, logs or files.
- Downloads (integrity checks), the bundled `llama-server` sidecar, and connections to local
  providers (Ollama, OpenAI-compatible servers).

Vulnerabilities in third-party software (llama.cpp, Hugging Face, Ollama, LM Studio, models
themselves) should be reported to their own projects.

## Privacy

Nido has no telemetry. Its network access is limited to Hugging Face (catalog and downloads)
and to the local or LAN providers you configure yourself.
