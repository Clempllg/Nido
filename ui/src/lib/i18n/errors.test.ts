import { describe, expect, it } from 'vitest';
import type { ErrorCode } from '#lib/api';
import { errorMessage } from './errors';
import { t } from './t';

// A new backend error code fails type-checking here until it gets a message.
const codes = {
  HardwareDetectionFailed: true,
  NetworkUnavailable: true,
  HfRateLimited: true,
  HfUnavailable: true,
  HfDisabled: true,
  HfEgressLimit: true,
  HfUnauthorized: true,
  HfGated: true,
  NotFound: true,
  InvalidGguf: true,
  InsufficientDiskSpace: true,
  ChecksumMismatch: true,
  DownloadFailed: true,
  ModelLoadFailed: true,
  OutOfMemory: true,
  RuntimeCrashed: true,
  GenerationFailed: true,
  Database: true,
  Io: true,
  Cancelled: true,
  InvalidInput: true,
  ProviderUnreachable: true,
  ProviderUnauthorized: true,
  VisionUnavailable: true,
  Unknown: true,
  DocumentUnreadable: true,
  DocumentTooLarge: true,
  DocumentsLocalOnly: true,
  FolderUnavailable: true
} satisfies Record<ErrorCode, true>;

describe('error messages (SPEC 9)', () => {
  it('map every error code to its own message', () => {
    for (const code of Object.keys(codes) as ErrorCode[]) {
      const message = errorMessage({ code });
      expect(message, code).not.toMatch(/^errors\./);
      if (code !== 'Unknown') expect(message, code).not.toBe(t('errors.Unknown'));
    }
  });

  it('say what to do next for the failures users can fix', () => {
    expect(errorMessage({ code: 'OutOfMemory' })).toMatch(/smaller quantization/);
    expect(errorMessage({ code: 'InsufficientDiskSpace' })).toMatch(
      /Free some space|models folder/
    );
    expect(errorMessage({ code: 'HfGated' })).toMatch(/token in Settings/);
    expect(errorMessage({ code: 'RuntimeCrashed' })).toMatch(/Reload/);
    expect(errorMessage({ code: 'NetworkUnavailable' })).toMatch(/offline/i);
  });

  it('falls back to the generic message for an unknown code', () => {
    expect(errorMessage({ code: 'Brand new' as ErrorCode })).toBe(t('errors.Unknown'));
  });
});
