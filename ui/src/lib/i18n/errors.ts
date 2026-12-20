import type { AppError } from '#lib/api';
import { t, type MessageKey } from './t';

/** Maps an `AppError` code to an actionable English message (SPEC 9). */
export function errorMessage(
  error: Pick<AppError, 'code'> & Partial<Pick<AppError, 'details'>>
): string {
  if (error.code === 'DownloadFailed' && error.details === 'large_file_rejected') {
    return t('errors.LargeFileRejected');
  }
  if (error.code === 'Io' && error.details === 'model_file_in_use') {
    return t('errors.ModelFileInUse');
  }
  const key = `errors.${error.code}` as MessageKey;
  const message = t(key);
  return message === key ? t('errors.Unknown') : message;
}
