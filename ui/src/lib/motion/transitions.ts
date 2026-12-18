import { cubicInOut } from 'svelte/easing';
import { crossfade, type TransitionConfig } from 'svelte/transition';
import { duration, easingFn, stagger, thinkingStates } from './tokens';
import { reduced } from './reduced.svelte';

/**
 * The only transitions components may use (SPEC 6.3). Every one of them collapses to a plain
 * opacity fade of `duration.instant` when Reduce motion is on.
 */

type Direction = 'in' | 'out' | 'both';
interface TransitionContext {
  direction: Direction;
}

export interface MotionParams {
  delay?: number;
  duration?: number;
}

function plainFade(delay = 0): TransitionConfig {
  return { delay, duration: duration.instant, css: (t) => `opacity: ${t}` };
}

function curve(ctx?: TransitionContext) {
  return ctx?.direction === 'out' ? easingFn.exit : easingFn.standard;
}

export interface FadeSlideParams extends MotionParams {
  x?: number;
  y?: number;
}

/** Fade plus a short slide (default 8 px up). */
export function fadeSlide(
  _node: Element,
  { x = 0, y = 8, delay = 0, duration: d = duration.base }: FadeSlideParams = {},
  ctx?: TransitionContext
): TransitionConfig {
  if (reduced.current) return plainFade(delay);
  return {
    delay,
    duration: ctx?.direction === 'out' ? duration.fast : d,
    easing: curve(ctx),
    css: (t, u) => `opacity: ${t}; transform: translate(${x * u}px, ${y * u}px)`
  };
}

export interface ScaleFadeParams extends MotionParams {
  start?: number;
  origin?: string;
}

/** Fade plus a scale from `start` (default 0.96) to 1, used by modals and popovers. */
export function scaleFade(
  _node: Element,
  { start = 0.96, origin, delay = 0, duration: d = duration.base }: ScaleFadeParams = {},
  ctx?: TransitionContext
): TransitionConfig {
  if (reduced.current) return plainFade(delay);
  return {
    delay,
    duration: ctx?.direction === 'out' ? duration.fast : d,
    easing: curve(ctx),
    css: (t) =>
      `opacity: ${t}; transform: scale(${start + (1 - start) * t});${
        origin ? ` transform-origin: ${origin};` : ''
      }`
  };
}

export interface SlidePanelParams extends MotionParams {
  side?: 'left' | 'right' | 'bottom';
}

/**
 * Slides a panel in from an edge. Side panels travel by their own size; a `bottom` panel sits
 * right above its trigger, so it only travels a short distance and fades fully. Travelling its
 * whole height would carry it, half transparent, over the trigger area.
 */
export function slidePanel(
  _node: Element,
  { side = 'right', delay = 0, duration: d = duration.slow }: SlidePanelParams = {},
  ctx?: TransitionContext
): TransitionConfig {
  if (reduced.current) return plainFade(delay);
  const axis = side === 'bottom' ? 'Y' : 'X';
  const sign = side === 'left' ? -1 : 1;
  if (side === 'bottom') {
    return {
      delay,
      duration: ctx?.direction === 'out' ? duration.fast : d,
      easing: ctx?.direction === 'out' ? easingFn.exit : easingFn.emphasized,
      css: (t, u) => `opacity: ${t}; transform: translateY(${u * 16}px)`
    };
  }
  return {
    delay,
    duration: ctx?.direction === 'out' ? duration.base : d,
    easing: ctx?.direction === 'out' ? easingFn.exit : easingFn.emphasized,
    css: (t, u) => `opacity: ${0.4 + 0.6 * t}; transform: translate${axis}(${sign * u * 100}%)`
  };
}

export interface StaggeredParams extends FadeSlideParams {
  index: number;
}

/** `fadeSlide` delayed by `index * stagger.step`, capped at `stagger.maxItems`. */
export function staggered(
  node: Element,
  { index, ...rest }: StaggeredParams,
  ctx?: TransitionContext
): TransitionConfig {
  const delay = Math.min(Math.max(index, 0), stagger.maxItems) * stagger.step;
  return fadeSlide(node, { y: 6, ...rest, delay: (rest.delay ?? 0) + delay }, ctx);
}

/** Crossfade pair (`[send, receive]`) for elements that move between places, e.g. a sliding pill. */
export function crossfadePair() {
  return crossfade({
    duration: () => (reduced.current ? duration.instant : duration.base),
    easing: easingFn.standard,
    fallback: (node) => fadeSlide(node, { y: 0 })
  });
}

/** The `[send, receive]` pair returned by {@link crossfadePair}. */
export type CrossfadePair = ReturnType<typeof crossfadePair>;

/**
 * Swaps a status line: the outgoing copy exits upward through a small blur while the incoming one
 * rises in from below (held back by `thinkingStates.gap`). Reduce motion: plain fade.
 */
export function thinkSwap(
  _node: Element,
  { delay = 0 }: MotionParams = {},
  ctx?: TransitionContext
): TransitionConfig {
  if (reduced.current) return plainFade(delay);
  const { swap, gap, distance, blur } = thinkingStates;
  const out = ctx?.direction === 'out';
  const sign = out ? -1 : 1;
  return {
    delay: out ? delay : delay + gap,
    duration: swap,
    easing: cubicInOut,
    css: (t, u) =>
      `opacity: ${t}; transform: translateY(${sign * u * distance}px); filter: blur(${u * blur}px)`
  };
}

/**
 * "Roulette" for a short label that changes (a model name): the old text rolls up and out while
 * the new one rolls in from below, with a touch of blur. The parent must clip (overflow-hidden).
 * Reduce motion: plain fade.
 */
export function rollSwap(
  _node: Element,
  { delay = 0, duration: d = duration.slow }: MotionParams = {},
  ctx?: TransitionContext
): TransitionConfig {
  if (reduced.current) return plainFade(delay);
  const out = ctx?.direction === 'out';
  return {
    delay,
    duration: d,
    easing: cubicInOut,
    css: (t, u) =>
      `opacity: ${t}; transform: translateY(${(out ? -1 : 1) * u * 100}%); filter: blur(${u * 2}px)`
  };
}
