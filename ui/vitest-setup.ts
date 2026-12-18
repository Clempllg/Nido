import '@testing-library/jest-dom/vitest';

// jsdom has no Web Animations API; Svelte's out-transitions need `element.animate`. The stub
// finishes immediately so outros complete and elements are removed like in a browser.
if (typeof Element !== 'undefined' && typeof Element.prototype.animate !== 'function') {
  Element.prototype.animate = function animate() {
    let onfinish: (() => void) | null = null;
    const animation = {
      cancel() {},
      finish() {},
      pause() {},
      play() {},
      currentTime: 0,
      get onfinish() {
        return onfinish;
      },
      set onfinish(fn: (() => void) | null) {
        onfinish = fn;
        if (fn) queueMicrotask(fn);
      },
      finished: Promise.resolve()
    };
    return animation as unknown as Animation;
  };
}

// jsdom has no ResizeObserver (bits-ui sliders observe their thumbs).
if (typeof globalThis.ResizeObserver === 'undefined') {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}
