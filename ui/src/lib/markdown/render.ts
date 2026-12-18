import { marked } from 'marked';
import type { Action } from 'svelte/action';
import { openExternal } from '#lib/api';
import { sanitizeHtml } from './sanitize';

/** Renders Markdown to sanitized HTML. */
export function renderMarkdown(source: string): string {
  const html = marked.parse(source, { async: false, gfm: true }) as string;
  return sanitizeHtml(html);
}

/** Opens `https:` links of rendered Markdown in the default browser. */
export const externalLinks: Action<HTMLElement> = (node) => {
  function onClick(event: MouseEvent) {
    const anchor = (event.target as Element | null)?.closest('a');
    const href = anchor?.getAttribute('href');
    if (!anchor || !href || !node.contains(anchor)) return;
    event.preventDefault();
    void openExternal(href);
  }
  node.addEventListener('click', onClick);
  return { destroy: () => node.removeEventListener('click', onClick) };
};
