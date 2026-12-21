import { afterEach, describe, expect, it, vi } from 'vitest';
import { initializeWindowsBackdrop, isWindowsPlatform } from './platform';

const { dataset } = document.documentElement;

afterEach(() => {
  delete dataset.windows;
  delete dataset.native;
  delete dataset.windowsMica;
  vi.unstubAllGlobals();
});

describe('isWindowsPlatform', () => {
  it('uses the platform flag initialized by the application shell', () => {
    expect(isWindowsPlatform()).toBe(false);
    dataset.windows = 'false';
    expect(isWindowsPlatform()).toBe(false);
    dataset.windows = 'true';
    expect(isWindowsPlatform()).toBe(true);
  });
});

describe('initializeWindowsBackdrop', () => {
  it.each([
    ['10.0.0', undefined],
    ['13.0.0', 'true'],
    [undefined, undefined]
  ])(
    'uses the opaque fallback unless the WebView2 hint supports Mica (%s)',
    async (platformVersion, tint) => {
      dataset.windows = 'true';
      dataset.native = 'true';
      const getHighEntropyValues = vi.fn().mockResolvedValue({ platformVersion });
      vi.stubGlobal('navigator', { userAgentData: { platform: 'Windows', getHighEntropyValues } });

      await initializeWindowsBackdrop();

      expect(getHighEntropyValues).toHaveBeenCalledWith(['platformVersion']);
      expect(dataset.windowsMica).toBe(tint);
    }
  );

  it('keeps the opaque fallback if the WebView2 hint fails', async () => {
    dataset.windows = 'true';
    dataset.native = 'true';
    const getHighEntropyValues = vi.fn().mockRejectedValue(new Error('Unavailable'));
    vi.stubGlobal('navigator', { userAgentData: { platform: 'Windows', getHighEntropyValues } });

    await initializeWindowsBackdrop();

    expect(dataset.windowsMica).toBeUndefined();
  });

  it('does not request the Windows version in a browser preview', async () => {
    dataset.windows = 'true';
    const getHighEntropyValues = vi.fn();
    vi.stubGlobal('navigator', { userAgentData: { platform: 'Windows', getHighEntropyValues } });

    await initializeWindowsBackdrop();

    expect(getHighEntropyValues).not.toHaveBeenCalled();
    expect(dataset.windowsMica).toBeUndefined();
  });
});
