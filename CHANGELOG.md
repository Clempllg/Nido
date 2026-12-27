# Changelog

All notable changes to this project will be documented in this file.

## Unreleased

- Settings: the Hardware section shows a plain CPU core count when the system reports no
  efficiency cores.
- Chat documents: PDF text is now extracted with the `lopdf` crate in a separate worker process
  instead of macOS PDFKit through `osascript`, so it no longer depends on macOS. The 256 KiB
  text limit is counted in UTF-8 bytes, as for the other document formats, instead of
  characters: PDFs in non-Latin scripts reach it sooner. Extraction quality can differ from
  PDFKit on unusual fonts.
- Chat documents: the PDF worker is now stopped when it uses more than 3 GiB of memory, so a
  crafted PDF can no longer exhaust the memory of the machine. The document is reported as
  unreadable.
- Engine: GPU layers now default to **Auto** for new settings. An existing setting saved as
  **All** continues to use **All**.
- Estimates: speed on the CPU now uses an efficiency of 0.62, calibrated on one Windows laptop.
  With partial GPU offload, the part in system RAM uses it too. Apple Silicon and models fully in
  VRAM are unchanged.

## 1.0.1

- Fix: the app bundle is now signed ad-hoc as a whole, so its signature is consistent. In 1.0.0
  the bundle had no sealed resources and a disk image downloaded with a browser could be
  reported as "damaged" with no **Open Anyway** option. The app is still not signed with an
  Apple Developer ID and not notarized, so the first launch still needs **Open Anyway**.
- Release: the DMG check now runs `codesign --verify --deep --strict` on the packaged app.

## 1.0.0

First release for Apple Silicon Macs running macOS 13 or later. The disk image is
unsigned and unnotarized.

- Marketplace: search and browse Hugging Face GGUF models, curated recommendations, and a
  Good / Fair / Poor / Won't fit rating for your Mac before downloading.
- Downloads: resumable, pausable downloads with a Downloads popover. Files are verified against
  the expected SHA-256 digest when available and by size otherwise.
- Installed models: list, reveal in Finder, delete, and re-rate against your hardware.
- Chat: streaming local chat through a bundled `llama-server` (llama.cpp), Markdown and code
  rendering, reasoning blocks, per-model options, chat history and search.
- Settings: appearance (theme, accent, density), accessibility (contrast, text size, reduced
  motion), hardware, models folder, Hugging Face token (stored in the macOS Keychain), About.
- About: version, bundled llama.cpp version, logs folder, and third-party notices.
- Providers: chat with models served by Ollama, LM Studio or any OpenAI-compatible server on
  this Mac or your network. Optional API keys are kept in the macOS Keychain. Settings has a
  Providers section with auto-detection of Ollama and LM Studio.
- Import existing models: register GGUF files found in Ollama, LM Studio, the Hugging Face cache
  or a folder you pick, in place and without copying. Removing an imported model from Nido only
  unregisters it; its file is never deleted.
- Chat: token usage on completed answers, background generation across chats (configurable),
  image attachments for vision models (PNG/JPEG with a `.mmproj.gguf` projector), and code
  snippets from pasted code or attached text files. Local chats can use text documents,
  PDFs with selectable text, and a folder of source material. Replies can show selected
  source passages. Chat history can be exported as Markdown.
- Privacy: Nido has no telemetry. Marketplace requests and downloads go to Hugging Face.
  Inference uses the bundled runtime on your Mac or the provider you select. Nido warns
  when a provider address points outside your Mac. See [Privacy](PRIVACY.md).
- Security hardening: strict Content Security Policy for the app window, a single Markdown
  sanitizer for rendered content, size limits on streamed responses and GGUF metadata,
  validated Hugging Face repository ids and pagination links, and sanitized model options.
- Release: GitHub Actions builds and verifies the Apple Silicon `.dmg`, then creates SHA-256
  checksums. A manual run uploads test artifacts. Pushing a `v*` tag creates a draft release
  for review.
