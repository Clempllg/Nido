import type { ReduceMotion } from '#lib/api/types/ReduceMotion';

const QUERY = '(prefers-reduced-motion: reduce)';

/** Resolves the Reduce motion setting against the macOS preference. */
export function resolveReduced(setting: ReduceMotion, systemPrefers: boolean): boolean {
  return setting === 'on' || (setting === 'system' && systemPrefers);
}

class ReducedMotion {
  setting = $state<ReduceMotion>('system');
  systemPrefers = $state(false);
  /** True when animations must collapse to a short fade. */
  current = $derived(resolveReduced(this.setting, this.systemPrefers));

  constructor() {
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      const query = window.matchMedia(QUERY);
      this.systemPrefers = query.matches;
      query.addEventListener('change', (e) => {
        this.systemPrefers = e.matches;
      });
    }
  }
}

export const reduced = new ReducedMotion();
