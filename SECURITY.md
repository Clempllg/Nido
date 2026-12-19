# Security policy

## Supported versions

Security fixes are made for the latest released version of Nido.

## Reporting a vulnerability

Please **do not open a public issue** for a security problem.

To report an issue privately, open the repository's **Security** tab and choose
**Report a vulnerability**. Include the following details.

- What you found and how it affects users
- Steps to reproduce the issue using sample data
- The Nido version and macOS version

Remove credentials, chat contents, and other personal data from logs before attaching them.
Please indicate whether you would like credit in a security advisory.

## What is in scope

- The Nido app and its Rust core (`crates/`, `src-tauri/`) and UI (`ui/`).
- Storage of Hugging Face tokens and provider API keys in the macOS Keychain.
- Download integrity checks, the bundled `llama-server` sidecar, and connections to
  Ollama or OpenAI-compatible providers.

Vulnerabilities in third-party software (llama.cpp, Hugging Face, Ollama, LM Studio, models
themselves) should be reported to their own projects.

## Privacy

See [Privacy](PRIVACY.md) for what Nido stores, what it sends to Hugging Face and configured
providers, and how to remove that data.
