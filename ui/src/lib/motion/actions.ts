import { Spring } from 'svelte/motion';
import type { Action } from 'svelte/action';
import { duration, easing, springs, stagger } from './tokens';
import { reduced } from './reduced.svelte';

export interface AppearParams {
  /** Position in a list; delays the animation by `stagger.step` per item. */
  index?: number;
  /** Rise distance in px. */
  y?: number;
}

/**
 * Fade + rise on mount (app launch, card grids). Uses the Web Animations API so it can be
 * applied to elements that are not part of a Svelte transition. Reduced motion: plain fade.
 */
export const appear: Action<HTMLElement, AppearParams | undefined> = (node, params) => {
  const { index = 0, y = 6 } = params ?? {};
  if (typeof node.animate !== 'function') return;
  const delay = Math.min(Math.max(index, 0), stagger.maxItems) * stagger.step;
  const keyframes = reduced.current
    ? [{ opacity: 0 }, { opacity: 1 }]
    : [
        { opacity: 0, transform: `translateY(${y}px)` },
        { opacity: 1, transform: 'translateY(0)' }
      ];
  const animation = node.animate(keyframes, {
    duration: reduced.current ? duration.instant : duration.base,
    delay: reduced.current ? 0 : delay,
    easing: easing.standard,
    fill: 'backwards'
  });
  return { destroy: () => animation.cancel() };
};

/** A spring-animated number (Svelte's `Spring`) configured from the shared presets. */
export function createSpring(initial: number, preset: keyof typeof springs = 'snappy') {
  return new Spring(initial, springs[preset]);
}
