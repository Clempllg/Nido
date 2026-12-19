import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { defaultSettings } from '#lib/api';
import { explore } from '#lib/stores/explore.svelte';
import { hardware } from '#lib/stores/hardware.svelte';
import { modelDetail } from '#lib/stores/modelDetail.svelte';
import { ratings } from '#lib/stores/ratings.svelte';
import { recommendations } from '#lib/stores/recommendations.svelte';
import { settings } from '#lib/stores/settings.svelte';
import Host from '#lib/testing/TestHost.svelte';
import ExplorePage from './explore/+page.svelte';
import RecommendedPage from './recommended/+page.svelte';

beforeEach(async () => {
  localStorage.clear();
  ratings.reset();
  await settings.update(structuredClone(defaultSettings));
  modelDetail.close();
  Object.assign(explore, {
    query: '',
    sort: 'downloads',
    task: 'all',
    size: 'any',
    compat: 'all',
    items: [],
    nextCursor: null,
    loaded: false,
    loading: false,
    error: null,
    moreError: null,
    stale: false
  });
  Object.assign(recommendations, { sections: [], loaded: false, error: null });
  hardware.profile = null;
});

describe('Explore page', () => {
  it('lists models with lazy ratings and keeps loading pages until the end', async () => {
    render(Host, { component: ExplorePage });
    expect(await screen.findByRole('list', { name: 'Models' })).toBeInTheDocument();
    // The mock serves 6 per page and the observer-less test environment keeps scrolling.
    await waitFor(() => expect(screen.getAllByRole('listitem')).toHaveLength(12), {
      timeout: 3000
    });
    expect(await screen.findByText('End of results')).toBeInTheDocument();
    await waitFor(
      () => expect(screen.getAllByText(/^~(Good|Fair|Poor|Won't fit)$/).length).toBe(12),
      {
        timeout: 3000
      }
    );
  });

  it('searches with a debounce and shows the empty state', async () => {
    const user = userEvent.setup();
    render(Host, { component: ExplorePage });
    await screen.findByRole('list', { name: 'Models' });
    await user.type(screen.getByRole('searchbox'), 'zzzz');
    expect(await screen.findByText('No models found', {}, { timeout: 3000 })).toBeInTheDocument();
  });

  it('shows the Offline pill for cached results', async () => {
    localStorage.setItem('nido.mock.offline', '1');
    render(Host, { component: ExplorePage });
    expect(await screen.findByText('Offline')).toBeInTheDocument();
  });

  it('rates every model for the compatibility filter, then lists only matches', async () => {
    explore.compat = 'good';
    render(Host, { component: ExplorePage });
    await waitFor(() => expect(explore.loaded && explore.nextCursor === null).toBe(true), {
      timeout: 4000
    });
    await waitFor(() => expect(explore.pendingRatings).toBe(0), { timeout: 4000 });
    const list = await screen.findByRole('list', { name: 'Models' });
    const badges = within(list).getAllByText(/^~(Good|Fair|Poor|Won't fit)$/);
    expect(badges.length).toBeGreaterThan(0);
    expect(badges.map((b) => b.textContent?.trim())).toEqual(badges.map(() => '~Good'));
    expect(within(list).getAllByRole('listitem').length).toBeLessThan(12);
  });

  it('opens the detail panel store when a card is clicked', async () => {
    const user = userEvent.setup();
    render(Host, { component: ExplorePage });
    await user.click(await screen.findByRole('button', { name: /^Qwen3-8B\b/ }));
    expect(modelDetail.open).toBe(true);
    expect(modelDetail.summary?.repoId).toBe('Qwen/Qwen3-8B-GGUF');
  });
});

describe('Recommended page', () => {
  it('shows the hardware card and the recommendation sections', async () => {
    render(Host, { component: RecommendedPage });
    expect(await screen.findByText(/13\.5 GB usable for models/)).toBeInTheDocument();
    expect(
      await screen.findByRole('heading', { name: 'Best for this computer' })
    ).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Fast & light' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Most capable that fits' })).toBeInTheDocument();
    const best = screen.getByRole('list', { name: 'Best for this computer' });
    expect(within(best).getAllByRole('listitem').length).toBeLessThanOrEqual(6);
    expect(within(best).getAllByText(/^~(Good|Fair)$/).length).toBeGreaterThan(0);
    expect(screen.queryByText('Offline')).not.toBeInTheDocument();
  });

  it('switches between rated GGUF recommendations and MLX suggestions', async () => {
    const user = userEvent.setup();
    render(Host, { component: RecommendedPage });
    const gguf = screen.getByRole('radio', { name: 'GGUF' });
    const mlx = screen.getByRole('radio', { name: 'MLX' });
    expect(gguf).toHaveAttribute('aria-checked', 'true');
    await screen.findByRole('heading', { name: 'Best for this computer' });

    await user.click(mlx);
    expect(mlx).toHaveAttribute('aria-checked', 'true');
    const suggestions = await screen.findByRole('region', { name: 'Popular MLX models' });
    expect(within(suggestions).getByText(/require a separate MLX runtime/)).toBeInTheDocument();
    const link = await within(suggestions).findByRole('button', {
      name: 'View on Hugging Face: prism-ml/Ternary-Bonsai-27B-mlx-2bit'
    });
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    try {
      await user.click(link);
      expect(open).toHaveBeenCalledWith(
        'https://huggingface.co/prism-ml/Ternary-Bonsai-27B-mlx-2bit',
        '_blank',
        'noopener,noreferrer'
      );
    } finally {
      open.mockRestore();
    }
    expect(within(suggestions).getByText('27B parameters')).toBeInTheDocument();
    expect(
      within(suggestions).queryByText(/^~?(Good|Fair|Poor|Won't fit)$/)
    ).not.toBeInTheDocument();
    // No fit rating for MLX, said plainly where the rating would be.
    expect(within(suggestions).getAllByText('Not rated for this computer').length).toBeGreaterThan(
      0
    );
    expect(
      screen.queryByRole('heading', { name: 'Best for this computer' })
    ).not.toBeInTheDocument();
    expect(modelDetail.open).toBe(false);

    await user.click(gguf);
    expect(
      await screen.findByRole('heading', { name: 'Best for this computer' })
    ).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'Popular MLX models' })).not.toBeInTheDocument();
  });

  it('flags cached recommendations as offline', async () => {
    localStorage.setItem('nido.mock.offline', '1');
    render(Host, { component: RecommendedPage });
    expect(await screen.findByText('Offline')).toBeInTheDocument();
  });

  it('opens a model from a recommendation', async () => {
    const user = userEvent.setup();
    render(Host, { component: RecommendedPage });
    const best = await screen.findByRole('list', { name: 'Best for this computer' });
    await user.click(within(best).getAllByRole('button')[0]!);
    expect(modelDetail.open).toBe(true);
  });
});
