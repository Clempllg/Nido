import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import type { InstalledModel } from '#lib/api';
import { models } from '#lib/stores/models.svelte';
import Host from '#lib/testing/TestHost.svelte';
import InstalledPage from './installed/+page.svelte';

const model = (
  id: string,
  name: string,
  bytes: number,
  lastUsedAt: number | null
): InstalledModel => ({
  id,
  repoId: `acme/${name}-GGUF`,
  quant: 'Q4_K_M',
  displayName: name,
  files: [],
  totalBytes: bytes,
  architecture: 'llama',
  sizeLabel: null,
  contextLength: 8192,
  available: true,
  installedAt: 1,
  lastUsedAt,
  rating: 'good',
  supportsThinking: false,
  source: 'nido'
});

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem(
    'nido.mock.installed',
    JSON.stringify([
      model('a', 'Alpha', 1e9, null),
      model('b', 'Bravo', 5e9, Date.now() - 86_400_000),
      model('c', 'Charlie', 3e9, Date.now() - 3_600_000)
    ])
  );
  models.loaded = false;
});

const names = () =>
  within(screen.getByRole('list', { name: 'Installed models' }))
    .getAllByRole('listitem')
    .map((li) => li.querySelector('p')?.textContent);

describe('Installed page', () => {
  it('sorts by last use and labels when each model was used', async () => {
    render(Host, { component: InstalledPage });
    await waitFor(() => expect(names()).toEqual(['Charlie', 'Bravo', 'Alpha']));
    expect(screen.getByText('Never used')).toBeInTheDocument();
    expect(screen.getAllByText(/^Used /)).toHaveLength(2);
  });

  it('deletes several models at once after a destructive confirmation', async () => {
    const user = userEvent.setup();
    render(Host, { component: InstalledPage });
    await screen.findByRole('checkbox', { name: 'Select Alpha' });
    await user.click(screen.getByRole('checkbox', { name: 'Select Alpha' }));
    await user.click(screen.getByRole('checkbox', { name: 'Select Bravo' }));
    expect(screen.getByText('2 models selected')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Delete…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Delete 2 models?' });
    expect(dialog.textContent).toMatch(/\(\d+(\.\d+)? GB\)/);
    await user.click(within(dialog).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(names()).toEqual(['Charlie']));
  });
});
