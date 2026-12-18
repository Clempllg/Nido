import type { Action } from 'svelte/action';
import { reduced } from './reduced.svelte';
import { streamText } from './tokens';

export interface StreamTextParams {
  /** True while the answer is still arriving. Nothing is animated once it is false. */
  active: boolean;
  /** Any value that changes whenever the rendered content may have changed (re-runs the action). */
  revision?: unknown;
}

const SKIP = new Set(['PRE', 'CODE', 'SCRIPT', 'STYLE']);

/**
 * "Streaming text" for a streamed answer: each new word resolves through opacity plus a small
 * blur, one every `streamText.gap` ms. The container's HTML is re-rendered on every update, so the
 * action keeps each word's start time by its position and re-applies the animation (with a
 * negative delay for words already under way) to the freshly rendered text. Words that finished
 * are left as plain text. Reduce motion: the action does nothing and the text simply appears.
 */
export const streamTextWords: Action<HTMLElement, StreamTextParams> = (node, initial) => {
  let params = initial;
  /** Start time (performance.now) of each word, by position in the answer. */
  const starts: number[] = [];
  let lastStart = 0;

  function textNodes(root: Node): Text[] {
    const out: Text[] = [];
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode(n) {
        for (let p = n.parentElement; p && p !== root; p = p.parentElement) {
          if (SKIP.has(p.tagName)) return NodeFilter.FILTER_REJECT;
        }
        return n.nodeValue && n.nodeValue.trim() !== ''
          ? NodeFilter.FILTER_ACCEPT
          : NodeFilter.FILTER_REJECT;
      }
    });
    for (let n = walker.nextNode(); n; n = walker.nextNode()) out.push(n as Text);
    return out;
  }

  function run() {
    if (!params.active || reduced.current || typeof node.animate !== 'function') return;
    const now = performance.now();
    let index = 0;
    for (const text of textNodes(node)) {
      const parent = text.parentElement;
      // Words wrapped by an earlier pass (the HTML of that block did not change).
      if (parent?.classList.contains('t-stream-w')) {
        index += 1;
        continue;
      }
      const parts = (text.nodeValue ?? '').split(/(\s+)/);
      const fragment = document.createDocumentFragment();
      for (const part of parts) {
        if (part === '') continue;
        if (/^\s+$/.test(part)) {
          fragment.appendChild(document.createTextNode(part));
          continue;
        }
        let start = starts[index];
        if (start === undefined) {
          start = Math.min(Math.max(now, lastStart + streamText.gap), now + streamText.maxLag);
          starts[index] = start;
          lastStart = start;
        }
        const span = document.createElement('span');
        span.className = 't-stream-w';
        span.textContent = part;
        fragment.appendChild(span);
        if (now - start < streamText.fade) {
          span.animate(
            [
              { opacity: 0, filter: `blur(${streamText.blur}px)` },
              { opacity: 1, filter: 'blur(0)' }
            ],
            {
              duration: streamText.fade,
              delay: start - now,
              easing: streamText.ease,
              fill: 'both'
            }
          );
        }
        index += 1;
      }
      text.replaceWith(fragment);
    }
  }

  run();
  return {
    update(next) {
      params = next;
      if (!next.active) {
        starts.length = 0;
        lastStart = 0;
        return;
      }
      run();
    }
  };
};
