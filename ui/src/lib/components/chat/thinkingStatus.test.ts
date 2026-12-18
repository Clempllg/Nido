import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { thinkingStates } from '#lib/motion';
import ThinkingStatus from './ThinkingStatus.svelte';

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const current = (container: HTMLElement) =>
  [...container.querySelectorAll('.nido-think-text')].map((n) => n.getAttribute('data-text'));

describe('ThinkingStatus', () => {
  it('exposes one static label to assistive technology', () => {
    render(ThinkingStatus);
    expect(screen.getByText('Thinking…', { selector: '.sr-only' })).toBeInTheDocument();
    for (const node of document.querySelectorAll('.nido-think-text')) {
      expect(node).toHaveAttribute('aria-hidden', 'true');
    }
  });

  it('shows a different phrase after each hold, never the same twice in a row', async () => {
    vi.useFakeTimers();
    const { container } = render(ThinkingStatus);
    let previous: string | null | undefined = current(container)[0];
    const seen = new Set<string | null | undefined>([previous]);
    for (let i = 0; i < 30; i++) {
      await vi.advanceTimersByTimeAsync(thinkingStates.hold);
      const now = current(container).at(-1);
      expect(now).not.toBe(previous);
      seen.add(now);
      previous = now;
    }
    expect(seen.size).toBeGreaterThan(10);
  });

  it('shows every phrase once before repeating any', async () => {
    vi.useFakeTimers();
    const { container } = render(ThinkingStatus);
    const first = current(container)[0];
    const round = new Set<string | null | undefined>([first]);
    for (let i = 0; i < 19; i++) {
      await vi.advanceTimersByTimeAsync(thinkingStates.hold);
      round.add(current(container).at(-1));
    }
    expect(round.size).toBe(20);
  });

  it('keeps the box as wide as the longest phrase', () => {
    const { container } = render(ThinkingStatus);
    expect(container.querySelector('.nido-think-sizer')?.textContent).toBe(
      'Looking at it from every angle…'
    );
  });
});
