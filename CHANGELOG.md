# Changelog

All notable changes to this project will be documented in this file.

## Unreleased

## 1.0.0

First release (unsigned, not notarized; Apple Silicon, macOS 13+).

- Marketplace: search and browse Hugging Face GGUF models, curated recommendations, and a
  Good / Fair / Poor / Won't fit rating for your Mac before downloading.
- Downloads: resumable, pausable downloads with checksum verification and a Downloads popover.
- Installed models: list, reveal in Finder, delete, and re-rate against your hardware.
- Chat: streaming local chat through a bundled `llama-server` (llama.cpp), Markdown and code
  rendering, reasoning blocks, per-model options, chat history and search.
- Settings: appearance (theme, accent, density), accessibility (contrast, text size, reduced
  motion), hardware, models folder, Hugging Face token (stored in the macOS Keychain), About.
- About: version, bundled llama.cpp version, logs folder, and third-party notices.
- Release: GitHub Actions workflow that builds the `.dmg` and SHA-256 checksums on `v*` tags;
  README, issue templates, and third-party notices.
