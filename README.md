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
  <img alt="Platform: macOS, Apple Silicon" src="https://img.shields.io/badge/macOS-Apple%20Silicon-0a60d0">
  <img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-0a60d0">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#contributing">Contributing</a>
</p>

Nido is a simple way to discover local LLMs and use them: find a model, download it, and chat
with it on your Mac. Every model gets a rating for your hardware
(**Good / Fair / Poor / Won't fit**) before you download it, so you never pull 20 GB for
something that will not run.

Nido is an open-source macOS app for Apple Silicon. Models come from Hugging Face (GGUF), and
chats run entirely on your Mac through a bundled [llama.cpp](https://github.com/ggml-org/llama.cpp)
`llama-server`. By default the only network access is to Hugging Face; if you connect a
provider (below), Nido also talks to that server, which is on your Mac unless you choose
otherwise.

![Chat](docs/screenshots/chat-dark.png)

| Marketplace | Explore | Settings |
|---|---|---|
| ![Marketplace](docs/screenshots/marketplace-light.png) | ![Explore](docs/screenshots/explore-dark.png) | ![Settings](docs/screenshots/settings-light.png) |

> The screenshots are of the app UI running with sample data (browser preview), not of a
> recording on real hardware. There are no demo GIFs yet.

## Features

- **Hardware-aware ratings**: each GGUF quantization is rated Good / Fair / Poor / Won't
  fit for your chip, memory and bandwidth, with an estimated speed.
- **Marketplace**: recommendations and search for GGUF models that run in Nido. Browse MLX
  suggestions separately and open their Hugging Face model cards. Running MLX requires a
  compatible external server.
- **Providers and existing models** (optional): chat with models served by Ollama, LM Studio
  or any OpenAI-compatible server on this Mac or your network, and import GGUF files you
  already have from Ollama, LM Studio, the Hugging Face cache or a folder, without copying
  them. Removing an imported model from Nido never deletes its file. Cloud APIs are not
  supported.
- **Downloads**: resumable and pausable, with checksum verification.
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
- **Private by design**: no telemetry; your Hugging Face token (optional, for gated models)
  and any provider API key are stored in the macOS Keychain only. Connections to providers
  are off until you add one, and Nido warns when a provider is not on your Mac.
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
notes or documentation. Before each answer Nido reads the folder again on your Mac (supported
text formats and PDFs, up to 200 files of 10 MB each; hidden files, `node_modules`, `build`,
`dist` and similar folders are skipped, symbolic links are not followed) and passes the
passages that match your question to the model, with their path as citation. The composer
shows how many files were read and skipped. Folder chats only run on Nido's local runtime.

## Requirements

- Apple Silicon Mac (M1 or later)
- macOS 13 (Ventura) or later

Intel Macs are not supported.

## Install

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

## Roadmap

Nido 1.0 covers discovering, rating, downloading and chatting. Ideas for later releases:

- Apple notarization and a Homebrew cask (a template is in `packaging/homebrew/`)
- Demo GIFs and more chat features
- More chips and refined speed estimates (see `docs/chip-table.md`)

See [CHANGELOG.md](CHANGELOG.md) for what changed.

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
