import type { Action } from 'svelte/action';

export interface InViewParams {
  /** Called when the element becomes visible. */
  onEnter: () => void;
  /** Stop observing after the first time (default true). */
  once?: boolean;
  /** Start loading before the element is actually on screen. */
  rootMargin?: string;
}

/**
 * Calls `onEnter` when the element scrolls into view (IntersectionObserver). Where the
 * observer is unavailable it fires immediately.
 */
export const inView: Action<HTMLElement, InViewParams> = (node, params) => {
  let current = params;
  if (typeof IntersectionObserver === 'undefined') {
    current.onEnter();
    return;
  }
  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        current.onEnter();
        if (current.once ?? true) observer.disconnect();
      }
    },
    { rootMargin: params.rootMargin ?? '200px' }
  );
  observer.observe(node);
  return {
    update(next) {
      current = next;
    },
    destroy: () => observer.disconnect()
  };
};
