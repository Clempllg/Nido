import { describe, expect, it } from 'vitest';
import type { ProviderModel } from '#lib/api';
import { uniqueById } from './providers.svelte';

const model = (id: string, displayName = id) => ({ id, displayName }) as ProviderModel;

describe('uniqueById', () => {
  it('keeps the first of duplicated ids and the order', () => {
    const out = uniqueById([model('a'), model('b'), model('a', 'again'), model('c')]);
    expect(out.map((m) => m.id)).toEqual(['a', 'b', 'c']);
    expect(out[0]!.displayName).toBe('a');
  });
});
