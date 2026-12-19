import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { downloads } from '#lib/stores/downloads.svelte';
import { recommendations } from '#lib/stores/recommendations.svelte';
import Host from '#lib/testing/TestHost.svelte';
import ChatEmpty from './ChatEmpty.svelte';

beforeEach(() => {
  localStorage.clear();
  Object.assign(recommendations, { sections: [], loaded: false, error: null });
});

describe('first run', () => {
  it('offers the best model for this computer with a direct download and no fake composer', async () => {
    const user = userEvent.setup();
    render(Host, { component: ChatEmpty });
    expect(screen.getByRole('heading', { name: 'Get your first model' })).toBeInTheDocument();
    expect(screen.queryByText('Load a model to start chatting')).not.toBeInTheDocument();
    const pick = await screen.findByRole('region', { name: 'Best model for this computer' });
    // Plain quality first, the quant code still visible.
    expect(pick.textContent).toMatch(/quality|Balanced/);
    expect(pick.querySelector('.font-mono')?.textContent).toMatch(/^[A-Z0-9_]+$/);
    const start = vi.spyOn(downloads, 'start').mockResolvedValue(undefined as never);
    await user.click(within(pick).getByRole('button', { name: 'Download' }));
    await waitFor(() => expect(start).toHaveBeenCalledOnce());
    expect(screen.getByRole('button', { name: 'Browse the Marketplace' })).toBeInTheDocument();
  });
});
