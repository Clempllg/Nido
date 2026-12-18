/** Placeholder module so the test setup has something to exercise until M2. */
export const APP_NAME = 'Nido';

export function appTitle(suffix?: string): string {
  return suffix ? `${APP_NAME} - ${suffix}` : APP_NAME;
}
