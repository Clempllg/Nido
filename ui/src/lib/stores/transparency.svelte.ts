const QUERY = '(prefers-reduced-transparency: reduce)';

/** Tracks the macOS "Reduce transparency" accessibility preference. */
class ReducedTransparency {
  current = $state(false);

  constructor() {
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      const query = window.matchMedia(QUERY);
      this.current = query.matches;
      query.addEventListener('change', (e) => {
        this.current = e.matches;
      });
    }
  }
}

export const reducedTransparency = new ReducedTransparency();
