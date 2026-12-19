<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/branding/nido-logo-white.svg">
    <img src="docs/branding/nido-logo.svg" alt="Nido" width="320">
  </picture>
</h1>

<p align="center">
  <strong>Discover, download and chat with local LLMs on your Mac.</strong><br>
  Nido rates every model for your machine before you download it.
</p>

<p align="center">
  <a href="https://github.com/Clempllg/Nido/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Clempllg/Nido/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/Clempllg/Nido/releases"><img alt="GitHub release" src="https://img.shields.io/github/v/release/Clempllg/Nido"></a>
  <img alt="Platform: macOS, Apple Silicon" src="https://img.shields.io/badge/macOS-Apple%20Silicon-0a60d0">
  <img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-0a60d0">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="PRIVACY.md">Privacy</a> ·
  <a href="#contributing">Contributing</a>
</p>

![Discover a model, download it and start a chat in Nido](docs/screenshots/demo.gif)

Nido estimates memory use and generation speed for each GGUF variant on your Mac.
Compare **Good**, **Fair**, **Poor** and **Won't fit** ratings before committing to a
multi-gigabyte download. The bundled [llama.cpp](https://github.com/ggml-org/llama.cpp)
server runs chats locally on Apple Silicon.

| Marketplace | Explore | Settings |
|---|---|---|
| ![Marketplace](docs/screenshots/marketplace-light.png) | ![Explore](docs/screenshots/explore-dark.png) | ![Settings](docs/screenshots/settings-light.png) |

> The [chat screenshot](docs/screenshots/chat-dark.png), previews and demo show the browser preview with sample data.

## Features

- **Hardware-aware ratings**: each GGUF quantization is rated Good / Fair / Poor / Won't
  fit for your chip, memory and bandwidth, with an estimated speed.
- **Marketplace**: recommendations and search for GGUF models that run in Nido. Browse MLX
  suggestions separately and open their Hugging Face model cards. Running MLX requires a
  compatible external server.
- **Providers and existing models** (optional): chat with models served by Ollama, LM Studio
  or any OpenAI-compatible server on this Mac or your network, and import GGUF files you
  already have from Ollama, LM Studio, the Hugging Face cache or a folder, without copying
  them. Removing an imported model from Nido leaves the original files in place.
- **Downloads**: resumable and pausable, with SHA-256 verification when an expected checksum
  is available and a size check otherwise.
- **Local chat**: streaming answers, Markdown and code blocks, reasoning blocks, per-model
  options, chat history and search. Completed answers show token usage when reported by the
  server. Prompt tokens cover the full submitted conversation context, including cached tokens
  and template formatting. Generated tokens include reasoning when the model produces it.
- **Background generation**: Answers keep generating when you switch chats by default.
  Change this in **Settings → General → Continue generation in background**. While a local
  answer is running, another chat waits to use the local runtime and can still use an external
  provider.
- **Code snippets**: Long code pastes become reviewable snippets. Use **Attach
  source files** or paste copied files into the composer to add non-empty UTF-8 text files up to
  256 KB each. Open a snippet to inspect or copy the highlighted code before sending and from
  chat history.
- **Privacy**. Nido has no telemetry and stores your optional Hugging Face token and provider
  API keys in the macOS Keychain. [Privacy guide](PRIVACY.md)
- **Accessible**: light and dark themes, accent colors, density, text size, high contrast and
  reduced motion.

### Images in local chats

Use a vision-capable GGUF model and obtain its matching multimodal projector GGUF from the
model publisher. Put the projector beside the model's first GGUF file and give it the same
base name with `.mmproj.gguf` at the end. For example, pair `Vision-Q4_K_M.gguf` with
`Vision-Q4_K_M.mmproj.gguf`. Use the model's **Reveal in Finder** action to locate the
folder, then unload and reload the model in Nido after adding the projector.

Click **Attach images** or paste an image into the composer. You can send up to four PNG or
JPEG files per message, up to 5 MiB each, with optional text. Images are stored with the
conversation on this Mac and included in later turns. Image conversations require a
compatible model served by Nido. Markdown export includes a marker for each attachment.

### Documents in local chats

Drop files onto an open chat or paste them into the composer. Attach a PDF with selectable
text or a UTF-8 document such as TXT, Markdown, or CSV, then ask a question about it. Nido
extracts the text on your Mac and selects excerpts for the local model on each turn. The
prompt asks the model to cite filenames and PDF page numbers. Expand **Selected sources**
under a reply to inspect the passages supplied to the model.

Conversations that contain documents use Nido's local runtime. Extracted text stays with the
conversation on this Mac. Scanned PDFs require OCR before attachment.

### A folder as chat context

Click the folder button in the composer to give a local chat a whole folder as context, such as
notes or documentation. Before each answer Nido checks the folder on your Mac and extracts passages that match your question. It
accepts supported text formats and PDFs, up to 200 files of 10 MiB each. Nido skips hidden
files, symbolic links, and common build folders such as `node_modules`, `build`, and `dist`.
The composer shows how many files were read and skipped. Folder chats use Nido's local
runtime.

## Requirements

- Apple Silicon Mac (M1 or later)
- macOS 13 (Ventura) or later

Intel Macs are not supported.

## Install

When a release is available, follow these steps.

1. Download `Nido_<version>_aarch64.dmg` and `SHA256SUMS.txt` from the
   [Releases](https://github.com/Clempllg/Nido/releases) page.
2. Optionally verify the download: `shasum -a 256 -c SHA256SUMS.txt` in the download folder.
3. Open the `.dmg` and drag Nido to `Applications`.

### Opening an unsigned app (Gatekeeper)

Nido is not signed with an Apple Developer ID and is not notarized yet, so macOS blocks the
first launch. Use either method:

**System Settings (macOS 15 Sequoia and later)**

1. Open Nido from `Applications`. macOS shows a message that it could not verify Nido is free
   of malware. Click **Done**.
2. Open **System Settings > Privacy & Security** and scroll to **Security**.
3. Click **Open Anyway** next to the message about Nido, then confirm with your password or
   Touch ID.

**macOS 13 and 14**: Control-click (right-click) Nido in `Applications`, choose **Open**, then
click **Open** in the dialog. (The Control-click shortcut no longer works on macOS 15 and later.)

**Terminal (any version)**: remove the quarantine flag, then open the app normally:

```bash
xattr -dr com.apple.quarantine /Applications/Nido.app
```

The exact dialog wording varies between macOS releases. Only do this for a download you got
from this repository's Releases page.

## How it works

The [Rust core](crates/nido-core/src/) reads GGUF metadata and estimates the memory
needed for model weights, the context cache and runtime overhead. The
[Svelte 5 interface](ui/src/lib/) updates each rating when you change the context
length. [Tauri](src-tauri/src/) connects the two and manages the macOS app.

## Build from source

Prerequisites: Xcode command line tools, Rust (stable, see `rust-toolchain.toml`), Node.js 22+,
pnpm, and `cmake` (to build the inference sidecar).

```bash
pnpm install
scripts/build-llama-server.sh   # builds llama-server from the tag in llama.cpp.version
pnpm tauri dev                  # development
pnpm tauri build                # release .app and .dmg in target/release/bundle/
```

Run the checks before opening a pull request:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -C ui lint
pnpm -C ui check
pnpm -C ui test
```

## FAQ

### Can I use Nido offline?

You can chat offline with a model already downloaded or imported into Nido. Marketplace
search, catalog refreshes, and downloads need access to Hugging Face. Chatting through an
external provider needs a connection to that server.

### Should I import a model or connect its provider?

| Option | Where inference runs | What you need |
|---|---|---|
| Download or import a GGUF | On your Mac, through Nido's bundled llama.cpp | A compatible GGUF file |
| Ollama | On the Ollama server you connect | A running Ollama server with a chat model, typically at `http://127.0.0.1:11434` |
| LM Studio or another OpenAI-compatible provider | On the server you connect | A running server with a compatible model and API, such as LM Studio at `http://127.0.0.1:1234` |

Add or detect providers in **Settings → Providers**. When you select a provider for a chat,
Nido sends the conversation context to the configured endpoint. Nido warns if the endpoint
address points outside your Mac. Images, documents, and folder context require the bundled
runtime.

### Why does a model rated Good run slowly or fail to load?

Ratings and speeds are estimates. Available memory changes as other apps run, and longer
context lengths use more memory. Try a smaller quantization or a shorter context. Make sure
there is enough free disk space for the model download as well.

### How do I get a gated model?

Accept the model's terms on its Hugging Face page, then add a fine-grained read-only token
with access to the repository in **Settings → Models & Storage**. Access and download limits
are set by Hugging Face and the model publisher.

### How do I remove my data?

Use **Delete Chat…** to delete a conversation and its saved attachments. For details on
deleting models, credentials, and all local app data, see [Privacy](PRIVACY.md#deleting-data).

## Roadmap

Nido 1.0 covers discovering, rating, downloading and chatting. Ideas for later releases:

- Apple notarization and distribution through the [Nido Homebrew tap](https://github.com/Clempllg/homebrew-nido)
- More chips and refined speed estimates (see `docs/chip-table.md`)

See [CHANGELOG.md](CHANGELOG.md) for changes and the [release runbook](docs/releasing.md) for packaging and verification.

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first; a good first issue
is adding a chip to the [chip table](docs/chip-table.md). Please follow the
[Code of Conduct](CODE_OF_CONDUCT.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Third-party software is listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) (including llama.cpp, MIT).

### Name and logo

The licenses above apply to the source code only. The name "Nido" and the Nido logo and app
icon (`src-tauri/icons/`, `docs/branding/`) are not covered by them: all rights reserved. The
files are included solely so that the project can be built from source and documented. You may not use the name or the
logo to identify a fork, a modified build, or any product or service that is not the official
Nido, without prior written permission. Referring to the project by name (for example, "based
on Nido") is fine.
