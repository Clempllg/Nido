import pkg from '../../package.json';

export const APP_NAME = 'Nido';
export const APP_VERSION: string = pkg.version;
export const REPOSITORY_URL = 'https://github.com/clempellegry/nido';

export function appTitle(suffix?: string): string {
  return suffix ? `${APP_NAME} - ${suffix}` : APP_NAME;
}
