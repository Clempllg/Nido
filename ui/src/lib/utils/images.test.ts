import { describe, expect, it } from 'vitest';
import { isImageDataUrl, limitMessageImages } from './images';

const png = 'data:image/png;base64,iVBORw0KGgo=';
const jpg = 'data:image/jpeg;base64,/9j/4AAQ';

describe('isImageDataUrl', () => {
  it('accepts PNG and JPEG data URLs only', () => {
    expect(isImageDataUrl(png)).toBe(true);
    expect(isImageDataUrl(jpg)).toBe(true);
    for (const bad of [
      'data:image/svg+xml;base64,PHN2Zz4=',
      'data:image/gif;base64,R0lG',
      'data:text/html;base64,PGI+',
      'https://example.com/x.png',
      'javascript:alert(1)',
      'data:image/png;base64,abc" onerror="x',
      'data:image/png,raw',
      '',
      42
    ])
      expect(isImageDataUrl(bad)).toBe(false);
  });
});

describe('limitMessageImages', () => {
  it('drops unsafe images and keeps untouched messages as they are', () => {
    const a: { id: string; images?: string[] } = { id: 'a' };
    const out = limitMessageImages([a, { id: 'b', images: [png, 'https://x/y.png'] }]);
    expect(out[0]).toBe(a);
    expect(out[1]!.images).toEqual([png]);
  });

  it('keeps only the newest images', () => {
    const messages = [
      { id: '1', images: [png, png] },
      { id: '2', images: [jpg] },
      { id: '3', images: [png, jpg] }
    ];
    const out = limitMessageImages(messages, 3);
    expect(out.map((m) => m.images?.length)).toEqual([undefined, 1, 2]);
    expect(out[0]).not.toHaveProperty('images');
  });

  it('returns the same array when nothing changes', () => {
    const messages = [{ id: '1', images: [png] }];
    expect(limitMessageImages(messages)).toBe(messages);
  });
});
