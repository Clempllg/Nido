import { afterEach, describe, expect, it, vi } from 'vitest';
import { reduced } from './reduced.svelte';
import { streamTextWords } from './streamText';

afterEach(() => {
  reduced.setting = 'system';
  reduced.systemPrefers = false;
});

function host(html: string) {
  const el = document.createElement('div');
  el.innerHTML = html;
  document.body.appendChild(el);
  if (!el.animate) {
    (el as unknown as { animate: unknown }).animate = undefined;
  }
  return el;
}

describe('streamTextWords', () => {
  it('wraps new words in spans and animates them', () => {
    const animate = vi.fn();
    const el = host('<p>Hello brave <strong>new</strong> world</p><pre><code>skip me</code></pre>');
    Element.prototype.animate = animate;
    streamTextWords(el, { active: true });
    const words = [...el.querySelectorAll('.t-stream-w')].map((w) => w.textContent);
    expect(words).toEqual(['Hello', 'brave', 'new', 'world']);
    expect(animate).toHaveBeenCalledTimes(4);
    expect(el.querySelector('pre')?.textContent).toBe('skip me');
    expect(el.textContent).toBe('Hello brave new worldskip me');
  });

  it('staggers word start times by the word gap', () => {
    const animate = vi.fn();
    Element.prototype.animate = animate;
    const el = host('<p>one two three</p>');
    streamTextWords(el, { active: true });
    const delays = animate.mock.calls.map((c) => (c[1] as { delay: number }).delay);
    expect(delays[1]! - delays[0]!).toBeCloseTo(60, 0);
    expect(delays[2]! - delays[1]!).toBeCloseTo(60, 0);
  });

  it('does nothing when inactive or when Reduce motion is on', () => {
    const animate = vi.fn();
    Element.prototype.animate = animate;
    const idle = host('<p>one two</p>');
    streamTextWords(idle, { active: false });
    expect(idle.querySelector('.t-stream-w')).toBeNull();
    reduced.setting = 'on';
    const calm = host('<p>one two</p>');
    streamTextWords(calm, { active: true });
    expect(calm.querySelector('.t-stream-w')).toBeNull();
    expect(animate).not.toHaveBeenCalled();
  });

  it('keeps word start times across re-renders so only new words animate', () => {
    const animate = vi.fn();
    Element.prototype.animate = animate;
    const el = host('<p>one two</p>');
    const action = streamTextWords(el, { active: true });
    animate.mockClear();
    el.innerHTML = '<p>one two three</p>';
    action?.update?.({ active: true });
    const calls = animate.mock.calls.map((c) => (c[1] as { delay: number }).delay);
    // All three are still inside their fade window; the third is the newest (largest delay).
    expect(calls).toHaveLength(3);
    expect(calls[2]!).toBeGreaterThan(calls[0]!);
  });
});
