/** Route changes use the View Transitions API when available (SPEC 6.3). */

type StartViewTransition = (update: () => Promise<void> | void) => unknown;

export function supportsViewTransitions(): boolean {
  return typeof document !== 'undefined' && 'startViewTransition' in document;
}

/**
 * Meant for SvelteKit's `onNavigate`: wraps the navigation in a view transition. Animations
 * themselves are CSS (`::view-transition-*` in app.css) and degrade to a fade when reduced.
 */
export function navigateWithTransition(navigation: {
  complete: Promise<void>;
}): Promise<void> | void {
  if (!supportsViewTransitions()) return;
  const start = (document as unknown as { startViewTransition: StartViewTransition })
    .startViewTransition;
  return new Promise<void>((resolve) => {
    start.call(document, async () => {
      resolve();
      await navigation.complete;
    });
  });
}
