import { render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import Host from '#lib/testing/TestHost.svelte';
import Layout from './+layout.svelte';

vi.mock('#lib/api/catalog', async (importOriginal) => ({
  ...(await importOriginal<typeof import('#lib/api/catalog')>()),
  hfRetryAfterSeconds: vi.fn().mockResolvedValue(42)
}));

describe('Marketplace layout rate-limit banner', () => {
  it('keeps the live region text stable and hides the ticking countdown from it', async () => {
    const children = createRawSnippet(() => ({ render: () => '<div></div>' }));
    render(Host, { component: Layout, childProps: { children } });
    const status = await screen.findByRole('status');
    await waitFor(() => expect(status).toHaveTextContent('Retrying in 42 seconds'));
    const countdown = screen.getByText(/Retrying in 42 seconds/);
    expect(countdown).toHaveAttribute('aria-hidden', 'true');
    const live = Array.from(status.children).filter(
      (c) => c.getAttribute('aria-hidden') !== 'true'
    );
    const liveText = live.map((c) => c.textContent).join(' ');
    expect(liveText).toBe('Hugging Face is limiting requests. Searches resume automatically.');
    expect(liveText).not.toMatch(/\d/);
  });
});
