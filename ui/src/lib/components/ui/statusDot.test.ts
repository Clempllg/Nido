import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import StatusDot from './StatusDot.svelte';

afterEach(() => vi.useRealTimers());

describe('StatusDot', () => {
  it('shows a progress ring while loading', () => {
    render(StatusDot, { status: 'loading', progress: 40, label: 'Loading model' });
    expect(screen.getByRole('progressbar', { name: 'Loading model' })).toHaveAttribute(
      'aria-valuenow',
      '40'
    );
  });

  it('completes the ring in green before settling on the dot when a load finishes', async () => {
    vi.useFakeTimers();
    const view = render(StatusDot, { status: 'loading', progress: 60, label: 'Loading model' });
    await view.rerender({ status: 'ready', progress: null, label: 'Loading model' });
    await vi.advanceTimersByTimeAsync(0);
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '100');
    await vi.advanceTimersByTimeAsync(1000);
    expect(screen.queryByRole('progressbar')).toBeNull();
  });

  it('shows no ring when it was never loading', () => {
    render(StatusDot, { status: 'ready' });
    expect(screen.queryByRole('progressbar')).toBeNull();
  });
});

describe('StatusDot fluidity', () => {
  it('never shows the dot before the completing ring when a load finishes', async () => {
    vi.useFakeTimers();
    const view = render(StatusDot, { status: 'loading', progress: 95, label: 'Loading model' });
    await view.rerender({ status: 'ready', progress: null, label: 'Loading model' });
    // Same tick as "ready": the ring is still there, no dot has been mounted yet.
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '100');
    expect(view.container.querySelector('.bg-good')).toBeNull();
  });

  it('keeps an indeterminate ring spinning while it completes', async () => {
    vi.useFakeTimers();
    const view = render(StatusDot, { status: 'loading', progress: null, label: 'Generating' });
    await view.rerender({ status: 'ready', progress: null, label: 'Generating' });
    expect(screen.getByRole('progressbar').getAttribute('class')).toContain('nido-spin');
  });

  it('does not spin a determinate ring while it completes', async () => {
    vi.useFakeTimers();
    const view = render(StatusDot, { status: 'loading', progress: 60, label: 'Loading' });
    await view.rerender({ status: 'ready', progress: null, label: 'Loading' });
    expect(screen.getByRole('progressbar').getAttribute('class')).not.toContain('nido-spin');
  });
});
