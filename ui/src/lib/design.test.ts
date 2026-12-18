/// <reference types="node" />
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const root = join(__dirname, '..');
const css = readFileSync(join(root, 'app.css'), 'utf8');

interface Rule {
  selectors: string[];
  vars: Record<string, string>;
}

/** Flat parse of app.css (`@media` wrappers are skipped, their inner rules are kept). */
const rules: Rule[] = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  selectors: m[1]
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split(',')
    .map((x) => x.trim()),
  vars: Object.fromEntries(
    [...m[2].matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((v) => [v[1], v[2].trim()])
  )
}));

/** Merged custom properties of every rule that lists `selector`. */
function vars(...selectors: string[]): Record<string, string> {
  const merged: Record<string, string> = {};
  for (const selector of selectors) {
    const found = rules.filter((r) => r.selectors.includes(selector));
    expect(found.length, `selector ${selector}`).toBeGreaterThan(0);
    for (const rule of found) Object.assign(merged, rule.vars);
  }
  return merged;
}

function luminance(hex: string): number {
  const c = hex.replace('#', '');
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(c.slice(i, i + 2), 16) / 255);
  const f = (v: number) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const accents = ['blue', 'purple', 'pink', 'orange', 'green', 'graphite'] as const;
const swatch = vars(':root');

function palette(theme: 'light' | 'dark', more: boolean) {
  const base = vars(theme === 'light' ? ':root' : `:root[data-theme='dark']`);
  const light = vars(`:root[data-theme='light']`);
  const merged = { ...(theme === 'light' ? { ...base, ...light } : base) };
  if (more) Object.assign(merged, vars(`:root[data-theme='${theme}'][data-contrast='more']`));
  return merged;
}

describe('design tokens (SPEC 6.2)', () => {
  it('define the spec palettes', () => {
    const light = palette('light', false);
    expect(light).toMatchObject({ '--bg': '#ffffff', '--surface': '#f5f5f7', '--fg': '#1d1d1f' });
    const dark = palette('dark', false);
    expect(dark).toMatchObject({
      '--bg': '#1c1c1e',
      '--surface': '#2c2c2e',
      '--elevated': '#3a3a3c',
      '--fg': '#f5f5f7'
    });
  });

  it('keep the system theme block identical to the dark theme block', () => {
    const dark = vars(`:root[data-theme='dark']`);
    const system = vars(`:root[data-theme='system']`);
    expect(system).toEqual(dark);
    expect(vars(`:root[data-theme='system'][data-contrast='more']`)).toEqual(
      vars(`:root[data-theme='dark'][data-contrast='more']`)
    );
  });

  it('declare all six accents', () => {
    for (const accent of accents) {
      expect(swatch[`--swatch-${accent}`], accent).toMatch(/^#[0-9a-f]{6}$/);
    }
  });

  for (const theme of ['light', 'dark'] as const) {
    for (const more of [false, true]) {
      describe(`${theme}${more ? ' + increased contrast' : ''}: WCAG AA text contrast`, () => {
        const p = palette(theme, more);
        const surfaces = ['--bg', '--surface', '--elevated'];

        it('text and secondary text on every surface', () => {
          for (const s of surfaces) {
            expect(contrast(p['--fg'], p[s]), `fg on ${s}`).toBeGreaterThanOrEqual(4.5);
            expect(
              contrast(p['--fg-secondary'], p[s]),
              `fg-secondary on ${s}`
            ).toBeGreaterThanOrEqual(4.5);
          }
        });

        it('rating text colors on bg and surface', () => {
          for (const r of ['good', 'fair', 'poor', 'wont']) {
            for (const s of ['--bg', '--surface']) {
              expect(contrast(p[`--${r}-text`], p[s]), `${r} on ${s}`).toBeGreaterThanOrEqual(4.5);
            }
          }
        });

        it('accent fills carry white text and accent text reads on the page', () => {
          for (const accent of accents) {
            const fill = swatch[`--swatch-${accent}`];
            expect(contrast('#ffffff', fill), `white on ${accent}`).toBeGreaterThanOrEqual(4.5);
            const text =
              theme === 'light'
                ? fill
                : vars(
                    `:root[data-theme='dark']${accent === 'blue' ? '' : `[data-accent='${accent}']`}`
                  )['--accent-text'];
            for (const s of ['--bg', '--surface']) {
              expect(contrast(text, p[s]), `${accent} text on ${s}`).toBeGreaterThanOrEqual(4.5);
            }
          }
        });
      });
    }
  }
});

describe('focus ring (SPEC 6.10)', () => {
  it('is visible on keyboard focus and always on with the setting', () => {
    expect(css).toMatch(/:focus-visible\s*\{[^}]*outline:\s*2px solid var\(--accent-text\)/);
    expect(css).toMatch(/html\[data-focus-ring='always'\] :focus\s*\{[^}]*outline/);
  });

  it('uses an accent text color that reads on the page in every theme (checked above)', () => {
    expect(css).toMatch(/--accent-text:/);
  });
});

describe('reduced motion tokens', () => {
  it('collapse CSS durations to 1ms, never 0', () => {
    const reduced = vars(`html[data-reduce-motion='true']`);
    for (const name of ['--dur-instant', '--dur-fast', '--dur-base', '--dur-slow']) {
      expect(reduced[name]).toBe('1ms');
    }
  });

  it('keep view transitions as plain fades', () => {
    expect(css).toMatch(/html\[data-reduce-motion='true'\]::view-transition-old\(root\)/);
    expect(css).toMatch(/html\[data-reduce-motion='true'\]::view-transition-new\(root\)/);
  });
});

describe('coding conventions (CLAUDE.md)', () => {
  function walk(dir: string): string[] {
    return readdirSync(dir).flatMap((name) => {
      const full = join(dir, name);
      if (full.includes(join('lib', 'api', 'types'))) return [];
      return statSync(full).isDirectory() ? walk(full) : [full];
    });
  }

  const files = walk(root).filter((f) => /\.(svelte|ts)$/.test(f) && !f.endsWith('.test.ts'));
  const svelteFiles = files.filter((f) => f.endsWith('.svelte'));
  const inside = (f: string, dir: string) => f.includes(join('lib', dir) + '/');

  it('only lib/motion imports svelte/transition', () => {
    const offenders = files.filter(
      (f) =>
        !inside(f, 'motion') && /from\s+['"]svelte\/transition['"]/.test(readFileSync(f, 'utf8'))
    );
    expect(offenders).toEqual([]);
  });

  it('only lib/api imports Tauri', () => {
    const offenders = files.filter(
      (f) => !inside(f, 'api') && /@tauri-apps/.test(readFileSync(f, 'utf8'))
    );
    expect(offenders).toEqual([]);
  });

  it('components use no hard-coded colors', () => {
    const offenders = svelteFiles.filter((f) =>
      /#[0-9a-fA-F]{6}\b|#[0-9a-fA-F]{3}\b|\brgba?\(|\bhsla?\(/.test(readFileSync(f, 'utf8'))
    );
    expect(offenders).toEqual([]);
  });

  it('components use Svelte 5 runes only', () => {
    const offenders = files.filter((f) =>
      /\bexport let\b|^\s*\$:\s|from\s+['"]svelte\/store['"]/m.test(readFileSync(f, 'utf8'))
    );
    expect(offenders).toEqual([]);
  });
});

describe('minimum hit area', () => {
  const px = (rem: string) => parseFloat(rem) * 16;

  it('documents the macOS 28px minimum pointer target', () => {
    const tokens = vars(':root');
    expect(px(tokens['--hit-min'])).toBe(28);
    // Small controls keep their visual size and are expanded to the minimum by .nido-hit.
    expect(px(tokens['--control-h-sm'])).toBeLessThan(28);
    expect(css).toMatch(/\.nido-hit::after\s*\{[^}]*max\(100%, var\(--hit-min\)\)/);
  });

  it('applies the expansion to every small button primitive', () => {
    const read = (f: string) => readFileSync(join(root, 'lib/components', f), 'utf8');
    expect(read('ui/IconButton.svelte')).toContain('nido-hit size-(--control-h-sm)');
    expect(read('ui/Button.svelte')).toContain('nido-hit h-(--control-h-sm)');
  });
});
