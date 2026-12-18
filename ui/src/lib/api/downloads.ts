import { call, isTauri } from './client';
import type { DownloadEvent } from './types/DownloadEvent';
import type { DownloadJob } from './types/DownloadJob';
import type { JobId } from './types/JobId';
import type { Quant } from './types/Quant';

export function startDownload(repoId: string, quant: Quant): Promise<JobId> {
  return call<JobId>('start_download', { repoId, quant });
}

export function pauseDownload(id: JobId): Promise<void> {
  return call<void>('pause_download', { id });
}

export function resumeDownload(id: JobId): Promise<void> {
  return call<void>('resume_download', { id });
}

/** Cancels a download and deletes its partial files; also dismisses a finished job. */
export function cancelDownload(id: JobId): Promise<void> {
  return call<void>('cancel_download', { id });
}

export function listDownloads(): Promise<DownloadJob[]> {
  return call<DownloadJob[]>('list_downloads');
}

/** Deletes partial files of downloads that no longer exist; resolves to the bytes freed. */
export function cleanupIncompleteDownloads(): Promise<number> {
  return call<number>('cleanup_incomplete_downloads');
}

/**
 * Subscribes to download changes (a Tauri `Channel` in the app, the in-memory mock in a
 * browser). Resolves to an unsubscribe function.
 */
export async function subscribeDownloads(
  handler: (event: DownloadEvent) => void
): Promise<() => void> {
  if (!isTauri()) {
    const { mockDownloadEvents } = await import('./mockDownloads');
    return mockDownloadEvents.subscribe(handler);
  }
  const { Channel } = await import('@tauri-apps/api/core');
  const channel = new Channel<DownloadEvent>();
  channel.onmessage = handler;
  await call<void>('subscribe_downloads', { channel });
  return () => {
    channel.onmessage = () => {};
  };
}
