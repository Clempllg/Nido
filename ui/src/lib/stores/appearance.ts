import type { Settings } from '#lib/api';

/** Mirrors the appearance-related settings onto <html> data attributes that app.css reads. */
export const APPEARANCE_CACHE_KEY = 'nido.appearance';

export function applyAppearance(
  root: HTMLElement,
  settings: Settings,
  reducedMotion: boolean,
  reducedTransparency = false
) {
  root.dataset.theme = settings.appearance.theme;
  root.dataset.accent = settings.appearance.accentColor;
  root.dataset.density = settings.appearance.density;
  root.dataset.contrast = settings.accessibility.increaseContrast ? 'more' : 'normal';
  root.dataset.textSize = settings.accessibility.textSize;
  root.dataset.reduceMotion = String(reducedMotion);
  root.dataset.reduceTransparency = String(reducedTransparency);
  root.dataset.focusRing = settings.accessibility.alwaysShowFocusRing ? 'always' : 'auto';
  cacheAppearance(root);
}

function cacheAppearance(root: HTMLElement) {
  const { theme, accent, density, contrast, textSize, reduceMotion, focusRing } = root.dataset;
  try {
    localStorage.setItem(
      APPEARANCE_CACHE_KEY,
      JSON.stringify({ theme, accent, density, contrast, textSize, reduceMotion, focusRing })
    );
  } catch {
    /* storage unavailable: the cache is only an optimization */
  }
}
