import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import Host from '#lib/testing/TestHost.svelte';
import Composer from './Composer.svelte';

function composer(props: Record<string, unknown> = {}) {
  const onpickfolder = vi.fn();
  const onremovefolder = vi.fn();
  render(Host, {
    component: Composer,
    childProps: {
      placeholder: 'Message',
      generating: false,
      onsend: vi.fn(),
      onstop: vi.fn(),
      allowFolder: true,
      onpickfolder,
      onremovefolder,
      ...props
    }
  });
  return { onpickfolder, onremovefolder };
}

const notes = { path: '/Users/me/Notes', name: 'Notes', files: 12, skipped: 2 };

describe('composer folder', () => {
  it('offers to pick a folder in local chats only', async () => {
    const { onpickfolder } = composer();
    await userEvent.click(screen.getByRole('button', { name: 'Use a folder as context' }));
    expect(onpickfolder).toHaveBeenCalledOnce();
  });

  it('hides the folder action when folders are not allowed', () => {
    composer({ allowFolder: false });
    expect(screen.queryByRole('button', { name: 'Use a folder as context' })).toBeNull();
  });

  it('shows the attached folder with what was read and removes it', async () => {
    const { onremovefolder } = composer({ folder: notes });
    expect(screen.getByText('Context folder · Notes')).toBeTruthy();
    expect(screen.getByTestId('folder-counts').textContent).toMatch(/12 files read\s*· 2 skipped/);
    expect(screen.getByRole('button', { name: 'Change the context folder' })).toBeTruthy();
    await userEvent.click(screen.getByRole('button', { name: 'Remove folder' }));
    expect(onremovefolder).toHaveBeenCalledOnce();
  });

  it('explains a folder that was moved or deleted', () => {
    composer({ folder: notes, folderUnavailable: true });
    expect(screen.getByRole('alert').textContent).toContain('moved or deleted');
    expect(screen.queryByTestId('folder-counts')).toBeNull();
  });
});
