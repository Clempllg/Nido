import type { HighlighterCore } from 'shiki/core';

/**
 * Syntax highlighting with shiki (SPEC 2, 6.5). Languages are loaded on first use, one dynamic
 * import each, so the app does not ship (or parse) grammars it never shows. The JavaScript
 * regex engine avoids shipping the Oniguruma WebAssembly module.
 */

type LangModule = () => Promise<{ default: unknown }>;

const languages: Record<string, LangModule> = {
  bash: () => import('shiki/langs/bash.mjs'),
  c: () => import('shiki/langs/c.mjs'),
  cpp: () => import('shiki/langs/cpp.mjs'),
  css: () => import('shiki/langs/css.mjs'),
  diff: () => import('shiki/langs/diff.mjs'),
  go: () => import('shiki/langs/go.mjs'),
  html: () => import('shiki/langs/html.mjs'),
  java: () => import('shiki/langs/java.mjs'),
  javascript: () => import('shiki/langs/javascript.mjs'),
  json: () => import('shiki/langs/json.mjs'),
  jsx: () => import('shiki/langs/jsx.mjs'),
  kotlin: () => import('shiki/langs/kotlin.mjs'),
  markdown: () => import('shiki/langs/markdown.mjs'),
  python: () => import('shiki/langs/python.mjs'),
  ruby: () => import('shiki/langs/ruby.mjs'),
  rust: () => import('shiki/langs/rust.mjs'),
  sql: () => import('shiki/langs/sql.mjs'),
  svelte: () => import('shiki/langs/svelte.mjs'),
  swift: () => import('shiki/langs/swift.mjs'),
  toml: () => import('shiki/langs/toml.mjs'),
  tsx: () => import('shiki/langs/tsx.mjs'),
  typescript: () => import('shiki/langs/typescript.mjs'),
  yaml: () => import('shiki/langs/yaml.mjs')
};

const aliases: Record<string, string> = {
  sh: 'bash',
  shell: 'bash',
  zsh: 'bash',
  console: 'bash',
  js: 'javascript',
  mjs: 'javascript',
  ts: 'typescript',
  py: 'python',
  rs: 'rust',
  yml: 'yaml',
  md: 'markdown',
  'c++': 'cpp',
  rb: 'ruby',
  kt: 'kotlin',
  golang: 'go'
};

/** Canonical grammar name for a fence label, or `null` when it is not supported. */
export function resolveLanguage(label: string | undefined): string | null {
  const name = (label ?? '').trim().toLowerCase().split(/\s+/)[0] ?? '';
  const canonical = Object.hasOwn(aliases, name) ? aliases[name]! : name;
  return Object.hasOwn(languages, canonical) ? canonical : null;
}

let highlighter: Promise<HighlighterCore> | null = null;

function getHighlighter(): Promise<HighlighterCore> {
  highlighter ??= (async () => {
    const [{ createHighlighterCore }, { createJavaScriptRegexEngine }, light, dark] =
      await Promise.all([
        import('shiki/core'),
        import('shiki/engine/javascript'),
        import('shiki/themes/github-light-high-contrast.mjs'),
        import('shiki/themes/github-dark.mjs')
      ]);
    return createHighlighterCore({
      themes: [light.default, dark.default],
      langs: [],
      engine: createJavaScriptRegexEngine()
    });
  })();
  return highlighter;
}

/**
 * Highlights `code` and returns shiki's HTML (every token carries `--shiki-light` and
 * `--shiki-dark` colors, picked by the app theme in `app.css`), or `null` for languages without
 * a grammar so the caller shows plain text. Shiki escapes the code itself.
 */
export async function highlight(code: string, label: string | undefined): Promise<string | null> {
  const lang = resolveLanguage(label);
  if (!lang) return null;
  try {
    const shiki = await getHighlighter();
    if (!shiki.getLoadedLanguages().includes(lang)) {
      const mod = await languages[lang]!();
      await shiki.loadLanguage(mod.default as never);
    }
    return shiki.codeToHtml(code, {
      lang,
      themes: { light: 'github-light-high-contrast', dark: 'github-dark' },
      defaultColor: false
    });
  } catch {
    return null;
  }
}
