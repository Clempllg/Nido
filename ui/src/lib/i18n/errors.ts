import type { AppError } from '#lib/api';
import { t, type MessageKey } from './t';

/** Maps an `AppError` code to an actionable English message (SPEC 9). */
export function errorMessage(error: Pick<AppError, 'code'>): string {
  const key = `errors.${error.code}` as MessageKey;
  const message = t(key);
  return message === key ? t('errors.Unknown') : message;
}
