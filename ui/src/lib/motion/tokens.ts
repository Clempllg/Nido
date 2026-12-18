/** Motion tokens (SPEC 6.3). CSS counterparts live in app.css as `--dur-*` and `--ease-*`. */
export const duration = { instant: 100, fast: 150, base: 250, slow: 350 } as const;

export const easing = {
  standard: 'cubic-bezier(0.2, 0.8, 0.2, 1)',
  emphasized: 'cubic-bezier(0.3, 0, 0, 1)',
  exit: 'cubic-bezier(0.4, 0, 1, 1)'
} as const;

export const springs = {
  snappy: { stiffness: 0.2, damping: 0.75 },
  gentle: { stiffness: 0.1, damping: 0.6 }
} as const;

export const stagger = { step: 30, maxItems: 10 } as const;

/** JS easing functions matching the CSS curves (`standard` ~ cubicOut, `emphasized` ~ quintOut). */
export const easingFn = {
  standard: (t: number): number => 1 - Math.pow(1 - t, 3),
  emphasized: (t: number): number => 1 - Math.pow(1 - t, 5),
  exit: (t: number): number => t * t * t
} as const;

/**
 * "Streaming text" (transitions.dev): words of a streamed answer resolve in order through opacity
 * plus a small blur. `gap` is the delay between words, `fade` how long one word takes.
 */
export const streamText = {
  gap: 60,
  fade: 350,
  blur: 1,
  /** Longest a word may wait behind the ones before it, so a fast stream never lags far behind. */
  maxLag: 500,
  ease: 'cubic-bezier(0.22, 1, 0.36, 1)'
} as const;

/**
 * "Thinking states" (transitions.dev): a status line that shimmers while a state holds, then swaps
 * to the next state (old line exits up through a small blur, new one rises in from below).
 */
export const thinkingStates = {
  hold: 2000,
  swap: 150,
  gap: 50,
  distance: 8,
  blur: 2
} as const;
