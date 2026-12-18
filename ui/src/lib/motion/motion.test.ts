import { afterEach, describe, expect, it } from 'vitest';
import { reduced, resolveReduced } from './reduced.svelte';
import { duration, easing, springs, stagger } from './tokens';
import { fadeSlide, scaleFade, slidePanel, staggered } from './transitions';

const node = document.createElement('div');

afterEach(() => {
  reduced.setting = 'system';
  reduced.systemPrefers = false;
});

describe('tokens', () => {
  it('match the spec', () => {
    expect(duration).toEqual({ instant: 100, fast: 150, base: 250, slow: 350 });
    expect(easing.standard).toBe('cubic-bezier(0.2, 0.8, 0.2, 1)');
    expect(springs.snappy).toEqual({ stiffness: 0.2, damping: 0.75 });
    expect(stagger).toEqual({ step: 30, maxItems: 10 });
  });
});

describe('reduced motion', () => {
  it('resolves the setting against the system preference', () => {
    expect(resolveReduced('on', false)).toBe(true);
    expect(resolveReduced('off', true)).toBe(false);
    expect(resolveReduced('system', true)).toBe(true);
    expect(resolveReduced('system', false)).toBe(false);
  });

  it('is reactive to the store fields', () => {
    expect(reduced.current).toBe(false);
    reduced.setting = 'on';
    expect(reduced.current).toBe(true);
    reduced.setting = 'system';
    reduced.systemPrefers = true;
    expect(reduced.current).toBe(true);
  });
});

describe('transitions', () => {
  const all = {
    fadeSlide: () => fadeSlide(node),
    scaleFade: () => scaleFade(node),
    slidePanel: () => slidePanel(node),
    staggered: () => staggered(node, { index: 3 })
  };

  it('move and fade when motion is allowed', () => {
    for (const [name, make] of Object.entries(all)) {
      const config = make();
      expect(config.css?.(0.5, 0.5), name).toContain('transform');
      expect(config.css?.(0.5, 0.5), name).toContain('opacity');
    }
  });

  it('collapse to a plain 100 ms fade when reduced', () => {
    reduced.setting = 'on';
    for (const [name, make] of Object.entries(all)) {
      const config = make();
      expect(config.duration, name).toBe(duration.instant);
      expect(config.css?.(0.5, 0.5), name).toBe('opacity: 0.5');
    }
  });

  it('staggers by 30 ms per index and caps at 10 items', () => {
    expect(staggered(node, { index: 0 }).delay).toBe(0);
    expect(staggered(node, { index: 4 }).delay).toBe(120);
    expect(staggered(node, { index: 99 }).delay).toBe(300);
  });

  it('exits faster than they enter', () => {
    const enter = fadeSlide(node, {}, { direction: 'in' }).duration;
    const leave = fadeSlide(node, {}, { direction: 'out' }).duration;
    expect(leave).toBeLessThan(enter as number);
  });
});

describe('pop action', () => {
  function animatedKeyframes() {
    const el = document.createElement('div');
    let captured: Keyframe[] = [];
    el.animate = ((keyframes: Keyframe[]) => {
      captured = keyframes;
      return { cancel() {} } as Animation;
    }) as typeof el.animate;
    return { el, keyframes: () => captured };
  }

  it('scales with a spring-like overshoot when motion is allowed', async () => {
    const { pop } = await import('./actions');
    const { el, keyframes } = animatedKeyframes();
    pop(el);
    expect(keyframes().some((k) => 'transform' in k)).toBe(true);
  });

  it('degrades to a plain fade with Reduce motion', async () => {
    const { pop } = await import('./actions');
    reduced.setting = 'on';
    const { el, keyframes } = animatedKeyframes();
    pop(el);
    expect(keyframes().every((k) => !('transform' in k))).toBe(true);
  });
});
