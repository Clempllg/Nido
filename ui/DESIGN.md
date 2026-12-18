---
name: Nido
description: A calm, Apple-native desktop workspace for finding, fitting and chatting with local LLMs.
colors:
  accent-blue: '#0a60d0'
  accent-blue-hover: '#0850ad'
  accent-purple: '#8944c7'
  accent-pink: '#c42a63'
  accent-orange: '#b05400'
  accent-green: '#1f7a3a'
  accent-graphite: '#636366'
  accent-fg: '#ffffff'
  light-bg: '#ffffff'
  light-surface: '#f5f5f7'
  light-elevated: '#ffffff'
  light-fg: '#1d1d1f'
  light-fg-secondary: '#6e6e73'
  dark-bg: '#1c1c1e'
  dark-surface: '#2c2c2e'
  dark-elevated: '#3a3a3c'
  dark-fg: '#f5f5f7'
  dark-fg-secondary: '#aaaaaf'
  good: '#34c759'
  good-text-light: '#1e7b34'
  fair: '#ff9f0a'
  fair-text-light: '#9a5b00'
  poor: '#ff3b30'
  poor-text-light: '#d70015'
  wont: '#6e6e73'
typography:
  title:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: '1.375rem'
    fontWeight: 600
    lineHeight: 1.3
  heading:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: '0.9375rem'
    fontWeight: 600
    lineHeight: 1.4
  body:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: '0.9375rem'
    fontWeight: 400
    lineHeight: 1.65
  label:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: '0.8125rem'
    fontWeight: 500
    lineHeight: 1.4
  caption:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: '0.75rem'
    fontWeight: 400
    lineHeight: 1.4
  code:
    fontFamily: "'SF Mono', ui-monospace, Menlo, monospace"
    fontSize: '0.8125rem'
    fontWeight: 400
    lineHeight: 1.55
rounded:
  sm: '6px'
  md: '10px'
  lg: '14px'
  xl: '20px'
  full: '9999px'
spacing:
  control-h: '2rem'
  control-h-sm: '1.5rem'
  row-py: '0.375rem'
  section-gap: '1.25rem'
  sidebar-width: '260px'
components:
  button-primary:
    backgroundColor: '{colors.accent-blue}'
    textColor: '{colors.accent-fg}'
    rounded: '{rounded.md}'
    height: '{spacing.control-h}'
    padding: '0 0.75rem'
  button-secondary:
    backgroundColor: '{colors.light-surface}'
    textColor: '{colors.light-fg}'
    rounded: '{rounded.md}'
    height: '{spacing.control-h}'
    padding: '0 0.75rem'
  model-card:
    backgroundColor: '{colors.light-surface}'
    textColor: '{colors.light-fg}'
    rounded: '{rounded.lg}'
    padding: '1rem'
  rating-badge-good:
    backgroundColor: '{colors.light-surface}'
    textColor: '{colors.good-text-light}'
    rounded: '{rounded.full}'
    padding: '0.125rem 0.5rem'
  sidebar-item:
    textColor: '{colors.light-fg-secondary}'
    rounded: '{rounded.md}'
    padding: '0.375rem 0.5rem'
---

# Design System: Nido

Derived from the shipped code (`ui/src/app.css`, `ui/src/lib/components`). Frontmatter values are the light theme unless named `dark-*`; dark and increased-contrast values live in `app.css`. Spec source: `docs/SPEC.md` section 6.

## Overview

**Creative North Star: "The Quiet Workbench"**

Nido is a tool you sit in front of for hours and a catalog you visit for minutes. The interface stays out of the way of both: system typography, neutral grays, one user-chosen accent, and hairline structure. Color is reserved for meaning. The single loud idea in the product is the fit rating (Good / Fair / Poor / Won't fit), and it is the only place where status color gets a fill.

The feel is native macOS: a translucent sidebar over a flat content pane, a compact 13 to 15 px type scale, 10 px control radii, soft ambient shadows only on things that lift (cards on hover, popovers, dialogs, the slide-over). Familiar over inventive; there are no custom scrollbars, no display faces, no decorative motion.

It rejects: dashboard chrome and chart-heavy "AI platform" styling, neon or gradient AI branding, glass used as decoration, and anything that makes a non-expert feel they need to read docs.

**Key Characteristics:**

- System font stack only (no webfonts), SF Mono for code and identifiers.
- Neutral layered grays: page, surface (sidebar, cards, inputs), elevated (popovers, selected segment).
- One accent, six user-selectable values, used for primary action, current selection and focus only.
- Status color means hardware fit, nothing else (plus the live runtime dot and error text).
- Density is a setting (comfortable / compact); Text size scales everything because sizes are in rem.

## Colors

A restrained neutral palette with a swappable accent; status colors carry the product promise.

### Primary

- **Accent** (`accent-blue` #0a60d0 default; purple, pink, orange, green, graphite selectable): fills primary buttons, the selected tab underline and sidebar pill (as `accent-subtle`, a 12-13% wash), progress. White text on every accent fill passes AA. As text or icon on the page it uses `accent-text` (brighter in dark mode, e.g. #4da3ff).

### Neutral

- **Page** (#ffffff light, #1c1c1e dark): content area. In the native window the sidebar is transparent over vibrancy; in a browser it falls back to Surface.
- **Surface** (#f5f5f7, #2c2c2e): sidebar fallback, cards, inputs, secondary buttons, user message bubbles.
- **Elevated** (#ffffff, #3a3a3c): popovers, menus, dialogs, selected segment.
- **Ink** (#1d1d1f, #f5f5f7) and **Ink secondary** (#6e6e73, #aaaaaf): all text; secondary is for metadata and always at least 4.5:1.
- **Border** (8% black / 8% white; 32% in increased contrast) and **Border strong** (16%; 55%).

### Status

- **Good** (#34c759 fill, #1e7b34 text light, #30d158 dark), **Fair** (#ff9f0a, #9a5b00 light), **Poor** (#ff3b30, #d70015 light, #ff6961 dark), **Won't fit** (gray, #6e6e73). Text variants are the AA-safe ones.
- **Tints** (`--good-tint`, `--fair-tint`, `--poor-tint`: 7% of the status color) and **edges** (30%) are derived with `color-mix` from the status tokens, so they follow every theme and contrast level. 7% is the ceiling at which status text keeps 4.5:1 on Surface.

### Named Rules

**The Status Is Fit Rule.** Good / Fair / Poor / Won't fit color appears only on ratings, the memory gauge, the runtime dot and error text. Never decorate with it.

**The One Accent Rule.** Accent marks the primary action, the current selection and focus. A screen has at most one filled accent control besides the selection.

## Typography

**Font:** system sans (`-apple-system`, SF Pro) for everything; `SF Mono` / `ui-monospace` for code. One family, hierarchy through size and weight.

### Hierarchy

- **Title** (600, 1.375rem): greeting and large empty-state headings.
- **Heading** (600, 0.9375rem): page title in the header, section headings, model names are 0.8125rem 600.
- **Body** (400, 0.9375rem, line-height 1.65): chat answers, composer, user messages. Answer prose is capped at 72ch; code blocks and tables use the full 760 px column.
- **Label** (500, 0.8125rem): buttons, tabs, form rows, README text.
- **Caption** (0.75rem): metadata, badges, hints, Kbd hints.
- Numerals are tabular wherever they sit in columns or change live (variant table, installed sizes, speeds, download progress, download counts).

## Layout

Two panes: a 260 px sidebar and a fluid content pane. Chat content is a 760 px centered column (808 px wrapper with 24 px gutters so message text aligns with the composer edge). Marketplace pages use a 3-column auto-fill card grid with 16 px gaps; the model detail panel is a right slide-over, 560 px wide. Spacing rhythm is Tailwind's 4 px steps; control height 2rem (1.75rem compact), row padding 0.375rem (0.1875rem compact). Minimum window 860 by 560.

## Elevation & Depth

Tonal layering first, shadow second. Cards sit at `shadow-sm` and lift 2 px with `shadow-md` on hover (dropped under Reduce motion). Popovers and menus use `shadow-md`; dialogs, settings and the slide-over use `shadow-lg`. All shadows have an offset and a soft blur; there are no colored halos or hard offsets.

**Shadow Vocabulary**

- `shadow-sm`: `0 1px 2px rgba(0,0,0,.06), 0 1px 1px rgba(0,0,0,.04)` (cards, inputs at rest)
- `shadow-md`: `0 6px 20px rgba(0,0,0,.10), 0 1px 3px rgba(0,0,0,.06)` (popovers, hovered cards)
- `shadow-lg`: `0 20px 60px rgba(0,0,0,.18), 0 4px 12px rgba(0,0,0,.08)` (dialogs, slide-over)

## Shapes

Radii: 6 px (code chips, tooltips), 10 px (buttons, inputs, rows), 14 px (cards, user bubbles), 20 px (composer, dialogs), full (badges, switches, dots). Borders are 1 px hairlines in `border`; increased contrast raises their alpha rather than their width.

## Components

- **Button:** 10 px radius, 2rem tall, 13 px medium. Primary (accent fill, white text), secondary (Surface fill, hairline), ghost (transparent, Surface on hover), danger (poor-text on transparent). Disabled is 50% opacity without pointer events.
- **Rating badge:** pill with a status dot, a 7% status tint, a 30% hairline edge and status text. Neutral and "Installed" badges use the same shape with Surface and a neutral hairline. Estimated ratings are prefixed with `~`.
- **Model card:** a single button (Surface, hairline, 14 px radius, `shadow-sm`). Name and author on top; rating badge, best quantization and speed (right-aligned, tabular) in the middle; size, flags and download count at the bottom. Loading shows a shimmer skeleton in the rating row.
- **Variant table:** right-aligned numeric columns with tabular figures, selected row on `accent-subtle`, Select ghost button becomes a primary "Selected".
- **Composer:** 20 px radius Surface container with one rounded focus ring (accent border plus a 1 px ring); the textarea opts out of the square default outline via `.nido-bare-focus`.
- **Sidebar item:** 10 px radius row, secondary ink, accent-subtle pill (shared-layout animated) with accent icon when current, Kbd hint trailing.
- **Popover / Menu / Dialog / Slide-over:** Elevated surface, hairline, `shadow-md` or `shadow-lg`; open with a short scale-fade, Reduce motion degrades to a plain fade.
- **Focus:** 2 px `accent-text` outline with 2 px offset on `:focus-visible` (always on for text fields; `Always show focus ring` forces it everywhere).

## Do's and Don'ts

### Do:

- **Do** take every color, radius, spacing and duration from `app.css` tokens; Tailwind's default palette is disabled on purpose.
- **Do** keep status text on the `*-text` tokens and verify AA in light, dark and increased contrast after touching them.
- **Do** put motion through `ui/src/lib/motion` with 100 to 350 ms durations and an exponential ease-out; Reduce motion collapses to a 100 ms fade.
- **Do** use tabular figures for any number that sits in a column or updates live.

### Don't:

- **Don't** add a webfont, a CDN asset or a display face.
- **Don't** use status color as decoration or add a second filled accent control on a screen.
- **Don't** nest cards, add side-stripe borders to rounded boxes, or use gradient text.
- **Don't** import `svelte/transition` in components or hardcode a hex, px radius or ms duration.
