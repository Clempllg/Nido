# Changelog

All notable changes to this project will be documented in this file.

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
- Providers: chat with models served by Ollama, LM Studio or any OpenAI-compatible server on
  this Mac or your network. Optional API keys are kept in the macOS Keychain. Settings has a
  Providers section with auto-detection of Ollama and LM Studio.
- Import existing models: register GGUF files found in Ollama, LM Studio, the Hugging Face cache
  or a folder you pick, in place and without copying. Removing an imported model from Nido only
  unregisters it; its file is never deleted.
- Chat: token usage on completed answers, background generation across chats (configurable),
  image attachments for vision models (PNG/JPEG with a `.mmproj.gguf` projector), and code
  snippets from pasted code or attached text files.
- Privacy: network access is limited to Hugging Face unless you connect a provider; a provider
  outside this Mac shows a warning.
- Security hardening: strict Content Security Policy for the app window, a single Markdown
  sanitizer for rendered content, size limits on streamed responses and GGUF metadata,
  validated Hugging Face repository ids and pagination links, and sanitized model options.
- Release: GitHub Actions workflow that builds the `.dmg` and SHA-256 checksums on `v*` tags;
  README, issue templates, and third-party notices.
