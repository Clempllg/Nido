import DOMPurify from 'dompurify';
import { marked } from 'marked';
import type { Action } from 'svelte/action';
import { openExternal } from '#lib/api';

/**
 * Tags and attributes that must never reach the DOM from a model card: remote images would
 * contact third-party hosts (SPEC 10: network access only to Hugging Face), the rest can
 * restyle or hijack the UI.
 */
const FORBIDDEN_TAGS = [
  'img',
  'picture',
  'source',
  'video',
  'audio',
  'svg',
  'math',
  'style',
  'link',
  'form',
  'input',
  'button',
  'textarea',
  'select',
  'iframe',
  'object',
  'embed'
];

/** Only `https:` links and in-page anchors survive; everything else is dropped. */
const ALLOWED_URI = /^(?:https:|#)/i;

/** Renders Markdown to sanitized HTML. */
export function renderMarkdown(source: string): string {
  const html = marked.parse(source, { async: false, gfm: true }) as string;
  return DOMPurify.sanitize(html, {
    FORBID_TAGS: FORBIDDEN_TAGS,
    FORBID_ATTR: ['style', 'srcset', 'src', 'target'],
    ALLOWED_URI_REGEXP: ALLOWED_URI
  });
}

/** Opens `https:` links of rendered Markdown in the default browser. */
export const externalLinks: Action<HTMLElement> = (node) => {
  function onClick(event: MouseEvent) {
    const anchor = (event.target as Element | null)?.closest('a');
    const href = anchor?.getAttribute('href');
    if (!anchor || !href || !node.contains(anchor)) return;
    event.preventDefault();
    if (href.startsWith('https://')) void openExternal(href);
  }
  node.addEventListener('click', onClick);
  return { destroy: () => node.removeEventListener('click', onClick) };
};
