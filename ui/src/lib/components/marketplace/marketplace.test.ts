import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { defaultSettings, searchModels, type ModelSummary, type VariantEstimate } from '#lib/api';
import { explore } from '#lib/stores/explore.svelte';
import { modelDetail } from '#lib/stores/modelDetail.svelte';
import { ratings } from '#lib/stores/ratings.svelte';
import { settings } from '#lib/stores/settings.svelte';
import FiltersBar from './FiltersBar.svelte';
import Host from '#lib/testing/TestHost.svelte';
import ModelCard from './ModelCard.svelte';
import ModelDetailPanel from './ModelDetailPanel.svelte';
import RatingBadge from './RatingBadge.svelte';
import VariantTable from './VariantTable.svelte';

async function summaryOf(repoId: string): Promise<ModelSummary> {
  const page = await searchModels({ query: repoId });
  const found = page.items.find((m) => m.repoId === repoId);
  if (!found) throw new Error(`missing mock repo ${repoId}`);
  return found;
}

beforeEach(async () => {
  localStorage.clear();
  ratings.reset();
  await settings.update(structuredClone(defaultSettings));
  modelDetail.close();
  explore.query = '';
  explore.compat = 'all';
  explore.size = 'any';
  explore.task = 'all';
  explore.sort = 'downloads';
  explore.items = [];
  explore.nextCursor = null;
  explore.loaded = false;
});

describe('RatingBadge', () => {
  it('labels every rating and prefixes approximate ones with ~', () => {
    const { rerender } = render(RatingBadge, { rating: 'good' });
    expect(screen.getByText('Good')).toBeInTheDocument();
    rerender({ rating: 'fair', approximate: true });
    expect(screen.getByText('~Fair')).toBeInTheDocument();
    rerender({ rating: 'wontFit', approximate: false });
    expect(screen.getByText("Won't fit")).toBeInTheDocument();
    rerender({ rating: 'poor' });
    expect(screen.getByText('Poor')).toBeInTheDocument();
  });

  it('explains the estimate with a tooltip and an accessible description', () => {
    render(RatingBadge, { rating: 'good', approximate: true });
    const hint = 'Estimated from the model size. Open the model for exact figures.';
    expect(screen.getByText(`. ${hint}`)).toHaveClass('sr-only');
    expect(screen.getByText('~Good').closest('[title]')).toHaveAttribute('title', hint);
  });
});

describe('ModelCard', () => {
  it('shows a provided rating without asking for one', async () => {
    const summary = await summaryOf('Qwen/Qwen3-8B-GGUF');
    const onopen = vi.fn();
    render(ModelCard, {
      summary,
      onopen,
      rating: {
        quant: 'Q4_K_M',
        estimate: {
          weightsBytes: 1,
          kvCacheBytes: 1,
          overheadBytes: 1,
          totalBytes: 3,
          budgetBytes: 10,
          memoryRatio: 0.3,
          tokensPerSecond: 27.6,
          rating: 'good',

          gpuLayers: null,
          isApproximate: false,
          contextLength: 8192
        }
      }
    });
    expect(screen.getByText('Good')).toBeInTheDocument();
    // Plain words lead; the quant code and t/s stay available.
    expect(screen.getByText('Balanced')).toHaveAttribute('title', 'Best variant: Q4_K_M');
    expect(screen.getByText('28 t/s')).toBeInTheDocument();
    expect(screen.getByText(/Fast/)).toBeInTheDocument();
    expect(screen.getByText('1M downloads')).toBeInTheDocument();
    expect(ratings.get(summary.repoId)).toBeUndefined();
    await userEvent.setup().click(screen.getByRole('button', { name: /Qwen3-8B/ }));
    expect(onopen).toHaveBeenCalledWith(summary);
  });

  it('rates itself lazily when visible and shows the approximate rating', async () => {
    const summary = await summaryOf('Qwen/Qwen3-4B-GGUF');
    render(ModelCard, { summary, onopen: vi.fn() });
    expect(screen.getByText('Rating…')).toBeInTheDocument(); // skeleton, announced to screen readers
    await waitFor(() =>
      expect(screen.getByText(/^~(Good|Fair|Poor|Won't fit)$/)).toBeInTheDocument()
    );
    expect(ratings.get(summary.repoId)?.status).toBe('done');
    expect(screen.getByText(/^~\d+ t\/s$/)).toBeInTheDocument();
  });

  it('shows the unavailable state for a completed card without an estimate', async () => {
    const summary = await summaryOf('Qwen/Qwen3-4B-GGUF');
    render(ModelCard, {
      summary,
      onopen: vi.fn(),
      rating: { quant: null, estimate: null, noVariants: false }
    });
    expect(screen.getByText('Rating unavailable')).toBeInTheDocument();
    expect(screen.queryByText('Rating…')).not.toBeInTheDocument();
  });

  it('omits the variant label for an approximate rating without a quant', async () => {
    const summary = await summaryOf('Qwen/Qwen3-4B-GGUF');
    render(ModelCard, {
      summary,
      onopen: vi.fn(),
      rating: {
        quant: null,
        estimate: {
          weightsBytes: 1,
          kvCacheBytes: 1,
          overheadBytes: 1,
          totalBytes: 3,
          budgetBytes: 10,
          memoryRatio: 0.3,
          tokensPerSecond: 20,
          rating: 'good',

          gpuLayers: null,
          isApproximate: true,
          contextLength: 8192
        }
      }
    });
    expect(screen.getByText('~Good')).toBeInTheDocument();
    expect(screen.queryByText(/Q4_K_M/)).not.toBeInTheDocument();
  });

  it('flags gated repositories', async () => {
    const summary = await summaryOf('google/gemma-3-4b-it-qat-q4_0-gguf');
    render(ModelCard, { summary, onopen: vi.fn() });
    expect(screen.getByText('Gated')).toBeInTheDocument();
  });
});

describe('VariantTable', () => {
  const variants = [
    { quant: 'Q8_0', totalSize: 8_000_000_000, files: [] },
    { quant: 'Q4_K_M', totalSize: 4_700_000_000, files: [] }
  ];
  const estimate = (
    quant: string,
    rating: 'good' | 'fair',
    recommended: boolean
  ): VariantEstimate => ({
    quant,
    recommended,
    estimate: {
      weightsBytes: 1e9,
      kvCacheBytes: 1e9,
      overheadBytes: 1e9,
      totalBytes: quant === 'Q8_0' ? 10e9 : 7e9,
      budgetBytes: 13.5e9,
      memoryRatio: 0.5,
      tokensPerSecond: quant === 'Q8_0' ? 11 : 19,
      rating,

      gpuLayers: null,
      isApproximate: false,
      contextLength: 8192
    }
  });

  it('lists memory, speed and rating per quantization and highlights the best one', () => {
    render(VariantTable, {
      variants,
      estimates: [estimate('Q8_0', 'fair', false), estimate('Q4_K_M', 'good', true)],
      selected: 'Q4_K_M',
      installed: ['Q4_K_M'],
      onselect: vi.fn()
    });
    const rows = screen.getAllByRole('row');
    expect(rows).toHaveLength(3); // header + 2
    const q4 = within(rows[2]!);
    expect(q4.getByText('Q4_K_M')).toBeInTheDocument();
    expect(q4.getByText('Recommended')).toBeInTheDocument();
    expect(q4.getByText('Installed')).toBeInTheDocument();
    expect(q4.getByText('4.4 GB')).toBeInTheDocument(); // size
    expect(q4.getByText('6.5 GB')).toBeInTheDocument(); // memory needed
    expect(q4.getByText('19 t/s')).toBeInTheDocument();
    expect(q4.getByText('Good')).toBeInTheDocument();
    expect(rows[2]).toHaveAttribute('aria-current', 'true');
    expect(within(rows[1]!).getByText('Fair')).toBeInTheDocument();
  });

  it('selects by clicking the row or the button', async () => {
    const onselect = vi.fn();
    const user = userEvent.setup();
    render(VariantTable, {
      variants,
      estimates: [estimate('Q8_0', 'fair', false), estimate('Q4_K_M', 'good', true)],
      selected: 'Q4_K_M',
      onselect
    });
    await user.click(screen.getByText('Q8_0'));
    expect(onselect).toHaveBeenLastCalledWith('Q8_0');
    await user.click(screen.getByRole('button', { name: 'Select Q8_0' }));
    expect(onselect).toHaveBeenCalledTimes(2);
  });

  it('warns for a large single file without disabling selection', async () => {
    const onselect = vi.fn();
    const file = { path: 'large.gguf', size: 65_400_000_000, sha256: null, split: null };
    render(VariantTable, {
      variants: [{ quant: 'Q8_0', totalSize: file.size, files: [file] }],
      estimates: [],
      selected: null,
      onselect
    });
    expect(screen.getByText(/Large single file/)).toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole('button', { name: 'Select Q8_0' }));
    expect(onselect).toHaveBeenCalledWith('Q8_0');
  });

  it('shows skeletons until the estimates arrive', () => {
    render(VariantTable, { variants, estimates: [], selected: null, onselect: vi.fn() });
    expect(screen.queryByText('Good')).not.toBeInTheDocument();
    expect(screen.getAllByRole('row')).toHaveLength(3);
  });
});

function renderPanel() {
  return render(Host, { component: ModelDetailPanel });
}

describe('ModelDetailPanel', () => {
  it('shows the variant table with memory, speed and ratings and a context selector', async () => {
    const user = userEvent.setup();
    renderPanel();
    void modelDetail.show(await summaryOf('Qwen/Qwen3-8B-GGUF'));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByRole('heading', { name: 'Qwen3-8B' })).toBeInTheDocument();
    expect(await within(dialog).findByRole('table')).toBeInTheDocument();
    await waitFor(() =>
      expect(within(dialog).getAllByText(/^(Good|Fair|Poor|Won't fit)$/).length).toBeGreaterThan(3)
    );
    expect(within(dialog).getByText('Recommended')).toBeInTheDocument();
    expect(within(dialog).getByText(/^Will use .* of 13\.5 GB available$/)).toBeInTheDocument();
    expect(within(dialog).getByText('License: apache-2.0')).toBeInTheDocument();

    // The recommended variant can be downloaded.
    expect(within(dialog).getByRole('button', { name: /^Download / })).toBeEnabled();

    // Changing the context length re-estimates.
    const gaugeBefore = within(dialog).getByText(/^Will use/).textContent;
    await user.click(within(dialog).getByRole('radio', { name: '32K' }));
    await waitFor(() => expect(modelDetail.contextLength).toBe(32768));
    await waitFor(() =>
      expect(within(dialog).getByText(/^Will use/).textContent).not.toBe(gaugeBefore)
    );

    // Selecting another variant moves the gauge.
    await user.click(within(dialog).getByRole('button', { name: 'Select Q8_0' }));
    expect(modelDetail.selectedQuant).toBe('Q8_0');
    // The button names the size; the plain quality and the exact code sit beside it.
    expect(
      within(dialog).getByRole('button', { name: /^Download \(.+ GB\)$/ })
    ).toBeInTheDocument();
    expect(within(dialog).getByTestId('download-action').textContent).toContain(
      'Near-full quality · Q8_0'
    );
    // Rows lead with a plain quality and keep the code for experts.
    expect(within(dialog).getAllByText('Q8_0').length).toBeGreaterThan(0);
    expect(within(dialog).getByText(/highest quality that runs well/)).toBeInTheDocument();
  });

  it('renders the README as sanitized Markdown', async () => {
    renderPanel();
    void modelDetail.show(await summaryOf('Qwen/Qwen3-8B-GGUF'));
    const dialog = await screen.findByRole('dialog');
    await within(dialog).findByRole('table');
    const link = await within(dialog).findByRole('link', { name: 'model card' });
    expect(link).toHaveAttribute('href', 'https://huggingface.co/Qwen/Qwen3-8B-GGUF');
    expect(dialog.querySelector('script, img')).toBeNull();
  });

  it('points gated repositories to Hugging Face instead of offering a download', async () => {
    renderPanel();
    void modelDetail.show(await summaryOf('google/gemma-3-4b-it-qat-q4_0-gguf'));
    const dialog = await screen.findByRole('dialog');
    expect(
      await within(dialog).findByRole('button', { name: 'Requires Access on Hugging Face' })
    ).toBeInTheDocument();
    expect(within(dialog).getByText('Gated')).toBeInTheDocument();
    expect(within(dialog).getByText(/add a token in Settings/)).toBeInTheDocument();
    expect(within(dialog).queryByRole('button', { name: /^Download/ })).not.toBeInTheDocument();
  });

  it('shows an offline pill for cached data and an error with Retry for failures', async () => {
    const user = userEvent.setup();
    localStorage.setItem('nido.mock.offline', '1');
    renderPanel();
    void modelDetail.show(await summaryOf('Qwen/Qwen3-8B-GGUF'));
    const dialog = await screen.findByRole('dialog');
    expect(await within(dialog).findByText('Offline')).toBeInTheDocument();
    localStorage.clear();

    void modelDetail.show({ ...(await summaryOf('Qwen/Qwen3-8B-GGUF')), repoId: 'nope/nope' });
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('could not be loaded');
    await user.click(within(alert).getByRole('button', { name: 'Retry' }));
    await waitFor(() => expect(modelDetail.error).not.toBeNull()); // still missing: error remains
  });

  it('closes with Escape', async () => {
    const user = userEvent.setup();
    renderPanel();
    void modelDetail.show(await summaryOf('Qwen/Qwen3-8B-GGUF'));
    await screen.findByRole('dialog');
    await user.keyboard('{Escape}');
    expect(modelDetail.open).toBe(false);
  });
});

describe('FiltersBar', () => {
  it('debounces the search text into the explore store and clears it', async () => {
    const user = userEvent.setup();
    render(Host, { component: FiltersBar });
    const input = screen.getByRole('searchbox', { name: 'Search models' });
    await user.type(input, 'qwen');
    expect(explore.query).toBe('qwen');
    await user.click(screen.getByRole('button', { name: 'Clear search' }));
    expect(explore.query).toBe('');
  });

  it('submits the search field on Enter', async () => {
    const user = userEvent.setup();
    const search = vi.spyOn(explore, 'search').mockResolvedValue();
    render(Host, { component: FiltersBar });
    await user.type(screen.getByRole('searchbox', { name: 'Search models' }), 'qwen{Enter}');
    expect(search).toHaveBeenCalledOnce();
    explore.setQuery('');
    search.mockRestore();
  });

  it('offers every sort order and updates compatibility', async () => {
    const user = userEvent.setup();
    render(Host, { component: FiltersBar });
    await user.click(screen.getByRole('combobox', { name: 'Sort By' }));
    // The listbox is not exposed to the accessibility tree in jsdom, so find options by text.
    for (const name of ['Most Downloaded', 'Trending', 'Recently Updated', 'Best Fit']) {
      expect(await screen.findByText(name, { selector: '[role=option] span' })).toBeInTheDocument();
    }
    await user.click(screen.getByText('Trending', { selector: '[role=option] span' }));
    expect(explore.sort).toBe('trending');
    await user.click(screen.getByRole('radio', { name: 'Good Only' }));
    expect(explore.compat).toBe('good');
    await user.click(screen.getByRole('radio', { name: 'Good & Fair' }));
    expect(explore.compat).toBe('goodFair');
  });
});
