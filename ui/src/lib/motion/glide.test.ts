import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { glideToBottom } from './glide';
import { reduced } from './reduced.svelte';

function scroller(scrollHeight: number, clientHeight: number, scrollTop: number) {
  const el = document.createElement('div');
  Object.defineProperty(el, 'scrollHeight', { value: scrollHeight, configurable: true });
  Object.defineProperty(el, 'clientHeight', { value: clientHeight, configurable: true });
  el.scrollTop = scrollTop;
  return el;
}

let now = 0;
let callbacks: FrameRequestCallback[] = [];

beforeEach(() => {
  now = 0;
  callbacks = [];
  vi.spyOn(performance, 'now').mockImplementation(() => now);
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => callbacks.push(cb));
  vi.stubGlobal('cancelAnimationFrame', () => {
    callbacks = [];
  });
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  reduced.setting = 'system';
  reduced.systemPrefers = false;
});

function advance(ms: number) {
  now += ms;
  const run = callbacks;
  callbacks = [];
  run.forEach((cb) => cb(now));
}

describe('glideToBottom', () => {
  it('glides down over time and lands exactly at the bottom', () => {
    const el = scroller(5000, 500, 0);
    glideToBottom(el);
    advance(100);
    expect(el.scrollTop).toBeGreaterThan(0);
    expect(el.scrollTop).toBeLessThan(4500);
    for (let i = 0; i < 40; i++) advance(20);
    expect(el.scrollTop).toBe(4500);
  });

  it('lands quickly even on a very long chat (at most 550 ms)', () => {
    const el = scroller(100000, 500, 0);
    glideToBottom(el);
    for (let i = 0; i < 28; i++) advance(20);
    expect(el.scrollTop).toBe(99500);
  });

  it('follows content that grows while gliding', () => {
    const el = scroller(3000, 500, 0);
    glideToBottom(el);
    advance(100);
    Object.defineProperty(el, 'scrollHeight', { value: 3600, configurable: true });
    for (let i = 0; i < 40; i++) advance(20);
    expect(el.scrollTop).toBe(3100);
  });

  it('stops when the user scrolls with the wheel', () => {
    const el = scroller(5000, 500, 0);
    glideToBottom(el);
    advance(100);
    const at = el.scrollTop;
    el.dispatchEvent(new Event('wheel'));
    advance(300);
    expect(el.scrollTop).toBe(at);
  });

  it('stops when the user presses the scrollbar', () => {
    const el = scroller(5000, 500, 0);
    glideToBottom(el);
    advance(100);
    const at = el.scrollTop;
    el.dispatchEvent(new Event('pointerdown'));
    advance(300);
    expect(el.scrollTop).toBe(at);
  });

  it('stops on a scroll event away from the animated position, not on its own', () => {
    const el = scroller(5000, 500, 0);
    glideToBottom(el);
    advance(100);
    el.dispatchEvent(new Event('scroll'));
    advance(100);
    const at = el.scrollTop;
    expect(at).toBeGreaterThan(0);
    el.scrollTop = at - 300; // the user drags back up
    el.dispatchEvent(new Event('scroll'));
    advance(300);
    expect(el.scrollTop).toBe(at - 300);
  });

  it('can be cancelled', () => {
    const el = scroller(5000, 500, 0);
    const cancel = glideToBottom(el);
    advance(100);
    const at = el.scrollTop;
    cancel();
    advance(300);
    expect(el.scrollTop).toBe(at);
  });

  it('jumps straight to the bottom with Reduce motion', () => {
    reduced.setting = 'on';
    const el = scroller(5000, 500, 0);
    glideToBottom(el);
    expect(el.scrollTop).toBe(4500);
  });
});
