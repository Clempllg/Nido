import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import RollingText from './RollingText.svelte';

describe('RollingText', () => {
  it('shows the text and swaps it when it changes', async () => {
    const view = render(RollingText, { text: 'Qwen3-8B' });
    expect(screen.getByText('Qwen3-8B')).toBeInTheDocument();
    await view.rerender({ text: 'Llama-3.2-3B' });
    expect(screen.getByText('Llama-3.2-3B')).toBeInTheDocument();
  });

  it('clips the rolling label so it never spills out of its box', () => {
    const { container } = render(RollingText, { text: 'Qwen3-8B' });
    expect(container.firstElementChild?.className).toContain('overflow-hidden');
  });
});
