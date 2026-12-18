import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { thinkingStates } from '#lib/motion';
import ThinkingStatus from './ThinkingStatus.svelte';

afterEach(() => vi.useRealTimers());

const visible = (container: HTMLElement) =>
  [...container.querySelectorAll('.nido-think-text')].map((n) => n.getAttribute('data-text'));

describe('ThinkingStatus', () => {
  it('exposes one static label to assistive technology', () => {
    render(ThinkingStatus);
    expect(screen.getByText('Thinking…', { selector: '.sr-only' })).toBeInTheDocument();
    for (const node of document.querySelectorAll('.nido-think-text')) {
      expect(node).toHaveAttribute('aria-hidden', 'true');
    }
  });

  it('moves to the next state after each hold', async () => {
    vi.useFakeTimers();
    const { container } = render(ThinkingStatus);
    expect(visible(container)).toContain('Thinking…');
    await vi.advanceTimersByTimeAsync(thinkingStates.hold);
    expect(visible(container)).toContain('Reading your message…');
    await vi.advanceTimersByTimeAsync(thinkingStates.hold);
    expect(visible(container)).toContain('Working through it…');
  });

  it('keeps the box as wide as the longest state', () => {
    const { container } = render(ThinkingStatus);
    expect(container.querySelector('.nido-think-sizer')?.textContent).toBe('Reading your message…');
  });
});
