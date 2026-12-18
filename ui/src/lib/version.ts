import pkg from '../../package.json';
// The tag the llama-server sidecar is built from (single source: llama.cpp.version).
import llamaCppTag from '../../../llama.cpp.version?raw';

export const APP_NAME = 'Nido';
export const APP_VERSION: string = pkg.version;
export const LLAMA_CPP_VERSION: string = llamaCppTag.trim();
export const REPOSITORY_URL = 'https://github.com/clempellegry/nido';

export function appTitle(suffix?: string): string {
  return suffix ? `${APP_NAME} - ${suffix}` : APP_NAME;
}
