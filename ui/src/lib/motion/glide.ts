import { reduced } from './reduced.svelte';
import { duration, easingFn } from './tokens';

export interface GlideOptions {
  /** Shortest and longest glide, in ms. The duration grows with the distance in between. */
  minMs?: number;
  maxMs?: number;
}

/**
 * Scrolls `el` quickly to its bottom with an ease-out glide (instead of a jump or the browser's
 * slow, variable smooth scroll). The target is re-read every frame, so content that grows while
 * gliding (a streaming answer, lazily rendered messages) is followed. Any wheel, touch or key
 * input from the user cancels it. Reduce motion: jumps straight to the bottom.
 * Returns a function that cancels the glide.
 */
export function glideToBottom(el: HTMLElement, options: GlideOptions = {}): () => void {
  const { minMs = duration.base, maxMs = 550 } = options;
  const bottom = () => el.scrollHeight - el.clientHeight;

  if (reduced.current) {
    el.scrollTop = bottom();
    return () => {};
  }

  const from = el.scrollTop;
  const distance = Math.max(0, bottom() - from);
  if (distance < 1) return () => {};

  // ~0.25 ms per px, clamped: a short hop is brisk, a long chat still lands in half a second.
  const total = Math.min(maxMs, Math.max(minMs, distance * 0.25));
  const start = performance.now();
  let frame = 0;
  let cancelled = false;
  /** Where the last frame left the scroller: a `scroll` event elsewhere came from the user. */
  let expected = from;

  const stop = () => {
    cancelled = true;
    cancelAnimationFrame(frame);
    el.removeEventListener('wheel', stop);
    el.removeEventListener('touchstart', stop);
    el.removeEventListener('keydown', stop);
    el.removeEventListener('pointerdown', stop);
    el.removeEventListener('scroll', onScroll);
  };

  // Our own writes fire `scroll` too; anything that lands elsewhere is the user (scrollbar drag,
  // trackpad momentum, keyboard).
  const onScroll = () => {
    if (Math.abs(el.scrollTop - expected) > 2) stop();
  };

  const step = (now: number) => {
    if (cancelled) return;
    const t = Math.min(1, (now - start) / total);
    const eased = easingFn.emphasized(t);
    expected = from + (bottom() - from) * eased;
    el.scrollTop = expected;
    if (t < 1) frame = requestAnimationFrame(step);
    else stop();
  };

  el.addEventListener('wheel', stop, { passive: true });
  el.addEventListener('touchstart', stop, { passive: true });
  el.addEventListener('keydown', stop);
  el.addEventListener('pointerdown', stop);
  el.addEventListener('scroll', onScroll, { passive: true });
  frame = requestAnimationFrame(step);
  return stop;
}
