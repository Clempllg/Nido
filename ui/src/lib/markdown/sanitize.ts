import DOMPurify from 'dompurify';

/**
 * Tags that must never reach the DOM from a model card or an answer: remote images would contact
 * third-party hosts (network access is limited to Hugging Face), the rest can restyle or hijack
 * the UI.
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

/** Sanitizes the HTML produced from untrusted Markdown. The single policy for the whole app. */
export function sanitizeHtml(html: string): string {
  return DOMPurify.sanitize(html, {
    FORBID_TAGS: FORBIDDEN_TAGS,
    FORBID_ATTR: ['style', 'srcset', 'src', 'target'],
    ALLOWED_URI_REGEXP: ALLOWED_URI
  });
}
