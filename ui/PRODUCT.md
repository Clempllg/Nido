# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Mac owners (Apple Silicon, macOS 13+) who want to run large language models locally but are not experts: they do not know quantization, context length or memory budgets. They open Nido to find a model that will actually run well on their machine, download it, and chat with it privately.

## Product Purpose

Nido is an open-source macOS desktop app (Tauri 2 + SvelteKit) to discover, download and chat with local LLMs (llama.cpp sidecar). Its core promise is that every model is rated for the user's own Mac (Good / Fair / Poor / Won't fit) before download. Success: a non-expert goes from launch to a streaming chat with a well-fitting model in minutes, without reading docs.

## Positioning

Unlike generic model runners, Nido measures the user's hardware and tells them up front, per model and per quantization, whether it will fit and how fast it will run.

## Operating Context

A native-feeling macOS window (transparent vibrancy sidebar, traffic lights inset, native menu and shortcuts), used for long chat sessions and occasional model browsing. Works offline once models and catalog cache exist. Three spaces: Chat, Marketplace (Recommended / Explore / Installed), Settings modal.

## Capabilities and Constraints

- Frontend: Svelte 5 runes only; shared state in stores; backend only via ui/src/lib/api; animations only via ui/src/lib/motion with a plain-fade fallback for Reduce motion; user-facing strings only via i18n (en.json, t()); colors, radii, spacing and durations only through design tokens.
- Themes (light/dark/system), accent colors, density, text size and increased contrast are user settings and must keep working.
- English-only UI. No unsafe code.
- Rating terms: Good, Fair, Poor, Won't fit.

## Brand Commitments

Name: Nido. Open source (MIT OR Apache-2.0). Apple-platform native feel is a binding expectation (see docs/SPEC.md §6).

## Evidence on Hand

No testimonials or benchmarks. Real data comes from the user's hardware profile and Hugging Face. Placeholder app icon only (src-tauri/icons/source.png); real artwork is not available and must not be fabricated.

## Product Principles

1. Tell the truth about fit before the user commits to a download.
2. Hide the jargon by default; reveal exact numbers on demand.
3. Feel native to macOS; motion is subtle and always degrades gracefully.
4. Local and private: no accounts, no cloud, clear offline states.
5. Accessible by default: keyboard-first, readable at any text size, AA contrast.

## Accessibility & Inclusion

WCAG 2.1 AA minimum, keyboard-only operation, VoiceOver support, Reduce motion and Increase contrast respected, text size scaling.
