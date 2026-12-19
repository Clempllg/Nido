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

async function openAddMenu() {
  await userEvent.click(screen.getByRole('button', { name: 'Add files or a folder' }));
  // The menu renders in a portal once open.
  await screen.findByText('Add files');
}

describe('composer + menu', () => {
  it('offers files and a folder from one + button', async () => {
    const { onpickfolder } = composer();
    await openAddMenu();
    expect(screen.getByText('Add files')).toBeTruthy();
    await userEvent.click(screen.getByText('Add a folder as context'));
    expect(onpickfolder).toHaveBeenCalledOnce();
  });

  it('offers only files when folders are not allowed', async () => {
    composer({ allowFolder: false });
    await openAddMenu();
    expect(screen.getByText('Add files')).toBeTruthy();
    expect(screen.queryByText('Add a folder as context')).toBeNull();
  });

  it('routes picked files like dropped ones', async () => {
    composer();
    const input = screen.getByTestId('composer-file-input') as HTMLInputElement;
    await userEvent.upload(input, new File(['const a = 1;\n'], 'main.ts', { type: 'text/plain' }));
    expect(await screen.findByText('main.ts')).toBeTruthy();
  });
});

describe('composer folder', () => {
  it('shows the attached folder with what was read and removes it', async () => {
    const { onremovefolder } = composer({ folder: notes });
    expect(screen.getByText('Context folder · Notes')).toBeTruthy();
    expect(screen.getByTestId('folder-counts').textContent).toMatch(/12 files read\s*· 2 skipped/);
    await userEvent.click(screen.getByRole('button', { name: 'Remove folder' }));
    expect(onremovefolder).toHaveBeenCalledOnce();
    await openAddMenu();
    expect(screen.getByText('Change the context folder')).toBeTruthy();
  });

  it('explains a folder that was moved or deleted', () => {
    composer({ folder: notes, folderUnavailable: true });
    expect(screen.getByRole('alert').textContent).toContain('moved or deleted');
    expect(screen.queryByTestId('folder-counts')).toBeNull();
  });
});
