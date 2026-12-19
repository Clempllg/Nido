import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { DownloadJob } from '#lib/api';
import { downloads } from '#lib/stores/downloads.svelte';
import Host from '#lib/testing/TestHost.svelte';
import DownloadRow from './DownloadRow.svelte';
import SidebarDownloads from './SidebarDownloads.svelte';

const row = (job: DownloadJob) => render(Host, { component: DownloadRow, childProps: { job } });

const base: DownloadJob = {
  id: 'j1',
  repoId: 'a/Tiny-GGUF',
  quant: 'Q4_K_M',
  files: [],
  state: { kind: 'queued' },
  createdAt: 1
};

beforeEach(() => vi.restoreAllMocks());

describe('DownloadRow', () => {
  it('shows progress, speed and remaining time while downloading', () => {
    const MB = 1024 ** 2;
    row({
      ...base,
      state: {
        kind: 'downloading',
        downloaded: 100 * MB,
        total: 200 * MB,
        bytesPerSecond: 10 * MB
      }
    });
    expect(screen.getByText('Tiny')).toBeInTheDocument();
    expect(screen.getByText('10.0 MB/s')).toBeInTheDocument();
    expect(screen.getByText('10s left')).toBeInTheDocument();
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '50');
  });

  it('pauses, resumes and cancels through the store', async () => {
    const pause = vi.spyOn(downloads, 'pause').mockResolvedValue();
    const resume = vi.spyOn(downloads, 'resume').mockResolvedValue();
    const cancel = vi.spyOn(downloads, 'cancel').mockResolvedValue();
    const user = userEvent.setup();
    const view = row({
      ...base,
      state: { kind: 'downloading', downloaded: 1, total: 2, bytesPerSecond: 0 }
    });
    await user.click(screen.getByRole('button', { name: 'Pause' }));
    expect(pause).toHaveBeenCalledWith('j1');
    await user.click(screen.getByRole('button', { name: 'Cancel download' }));
    // Part of the file exists: cancelling asks first, and keeping it does nothing.
    expect(cancel).not.toHaveBeenCalled();
    await user.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(cancel).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Cancel download' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Discard Download' }));
    expect(cancel).toHaveBeenCalledWith('j1');
    view.unmount();
    row({ ...base, state: { kind: 'paused', downloaded: 1, total: 2 } });
    await user.click(screen.getByRole('button', { name: 'Resume' }));
    expect(resume).toHaveBeenCalledWith('j1');
  });

  it('shows verifying, installed and failure states', async () => {
    const view = row({ ...base, state: { kind: 'verifying' } });
    expect(screen.getByText('Verifying…')).toBeInTheDocument();
    view.unmount();
    const done = row({ ...base, state: { kind: 'completed' } });
    expect(screen.getByText('Installed')).toBeInTheDocument();
    done.unmount();
    row({
      ...base,
      state: {
        kind: 'failed',
        error: { code: 'ChecksumMismatch', message: 'x', details: null }
      }
    });
    expect(screen.getByRole('alert')).toHaveTextContent('corrupted');
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument();
  });
});

describe('SidebarDownloads', () => {
  it('opens a floating downloads panel when clicked', async () => {
    vi.spyOn(downloads, 'activeCount', 'get').mockReturnValue(1);
    vi.spyOn(downloads, 'list', 'get').mockReturnValue([
      { ...base, state: { kind: 'downloading', downloaded: 1, total: 2, bytesPerSecond: 0 } }
    ]);
    const user = userEvent.setup();
    render(Host, { component: SidebarDownloads, childProps: {} });
    await user.click(screen.getByRole('button', { name: /1 download in progress/i }));
    expect(await screen.findByLabelText('Downloads')).toBeInTheDocument();
    expect(screen.getByText('Tiny')).toBeInTheDocument();
  });
});
