import { describe, expect, it, vi } from 'vitest';

// The catalog has no plural entries yet, so exercise the plural path with a stub catalog.
vi.mock('./en.json', () => ({
  default: {
    items: { one: '{count} model', other: '{count} models' },
    plain: 'ok'
  }
}));

describe('t() plurals', () => {
  it('selects one/other from count', async () => {
    const { t } = await import('./t');
    expect(t('items' as never, { count: 1 })).toBe('1 model');
    expect(t('items' as never, { count: 0 })).toBe('0 models');
    expect(t('items' as never, { count: 12 })).toBe('12 models');
  });
});
