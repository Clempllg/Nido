import type { Action } from 'svelte/action';

/**
 * Svelte action for single-line `truncate` text: while the text is cut off by an ellipsis it
 * carries the full text as a native `title` tooltip, otherwise no tooltip is shown. The check
 * runs on hover and focus, so it costs nothing for long lists.
 */
export const titleWhenTruncated: Action<HTMLElement> = (node) => {
  const update = () => {
    if (node.scrollWidth > node.clientWidth) node.title = node.textContent?.trim() ?? '';
    else node.removeAttribute('title');
  };
  node.addEventListener('pointerenter', update);
  node.addEventListener('focusin', update);
  return {
    destroy() {
      node.removeEventListener('pointerenter', update);
      node.removeEventListener('focusin', update);
    }
  };
};
