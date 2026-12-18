import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { svelteTesting } from '@testing-library/svelte/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [
    tailwindcss(),
    sveltekit({
      adapter: adapter({ pages: 'build', assets: 'build', fallback: 'index.html', strict: false })
    }),
    svelteTesting()
  ],
  build: {
    // The only chunk above 500 kB is shiki's C/C++ grammar (with its embedded GLSL, SQL and
    // regular-expression grammars). It is loaded on demand the first time a C or C++ block is
    // shown (lib/markdown/highlight.ts), so it is not part of startup: the limit is raised for
    // it rather than dropping a language models use constantly. Every other chunk stays small.
    chunkSizeWarningLimit: 900
  },
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: '127.0.0.1' },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.{test,spec}.{js,ts}'],
    setupFiles: ['./vitest-setup.ts']
  }
});
