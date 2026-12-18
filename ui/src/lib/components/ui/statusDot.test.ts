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
