import type { Settings } from './types/Settings';

/** Settings used before the backend answers (and by the browser mock). Mirrors `nido-core`. */
export const defaultSettings: Settings = {
  version: 1,
  general: {
    defaultModelId: null,
    defaultPreset: 'balanced',
    newChatModel: 'lastUsed',
    launchAtLogin: false,
    continueGenerationInBackground: true
  },
  appearance: { theme: 'system', accentColor: 'blue', density: 'comfortable' },
  accessibility: {
    reduceMotion: 'system',
    increaseContrast: false,
    textSize: 'm',
    alwaysShowFocusRing: false
  },
  models: { directory: '' },
  engine: {
    contextLength: 8192,
    gpuLayers: 'auto',
    flashAttention: 'auto',
    threads: 'auto',
    batchSize: null,
    estimateContextLength: 8192
  },
  downloads: { concurrent: 1 },
  ui: { sidebarCollapsed: false, lastSettingsSection: 'general' }
};
