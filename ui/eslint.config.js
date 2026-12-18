import js from '@eslint/js';
import prettier from 'eslint-config-prettier';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';

export default ts.config(
  { ignores: ['build/', '.svelte-kit/', 'node_modules/', 'src/lib/api/types/'] },
  js.configs.recommended,
  ...ts.configs.recommended,
  ...svelte.configs['flat/recommended'],
  prettier,
  ...svelte.configs['flat/prettier'],
  {
    languageOptions: { globals: { ...globals.browser, ...globals.node } }
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts', '**/*.svelte.js'],
    languageOptions: { parserOptions: { parser: ts.parser } }
  },
  // CLAUDE.md: animations only through lib/motion, backend only through lib/api.
  restrict({
    ignores: ['src/lib/motion/**', 'src/lib/api/**', 'src/**/*.test.ts'],
    transition: true,
    tauri: true
  }),
  restrict({ files: ['src/lib/motion/**'], ignores: ['src/**/*.test.ts'], tauri: true }),
  restrict({ files: ['src/lib/api/**'], ignores: ['src/**/*.test.ts'], transition: true })
);

/**
 * @param {{ files?: string[]; ignores?: string[]; transition?: boolean; tauri?: boolean }} options
 */
function restrict({
  files = ['src/**/*.{ts,svelte}'],
  ignores = [],
  transition = false,
  tauri = false
}) {
  const paths = transition
    ? [{ name: 'svelte/transition', message: 'Import transitions from #lib/motion instead.' }]
    : [];
  const patterns = tauri
    ? [{ group: ['@tauri-apps/*'], message: 'Call the backend only through #lib/api.' }]
    : [];
  return {
    files,
    ignores,
    rules: {
      'no-restricted-imports': /** @type {['error', object]} */ (['error', { paths, patterns }])
    }
  };
}
