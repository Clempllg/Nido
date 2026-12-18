import { describe, expect, it } from 'vitest';
import { titleWhenTruncated } from './truncation';

function setup(scrollWidth: number, clientWidth: number) {
  const node = document.createElement('span');
  node.textContent = ' A very long chat title ';
  Object.defineProperty(node, 'scrollWidth', { value: scrollWidth });
  Object.defineProperty(node, 'clientWidth', { value: clientWidth });
  titleWhenTruncated(node);
  node.dispatchEvent(new Event('pointerenter'));
  return node;
}

describe('titleWhenTruncated', () => {
  it('sets the full text as tooltip when the text is cut off', () => {
    expect(setup(300, 100).title).toBe('A very long chat title');
  });

  it('adds no tooltip when the text fits', () => {
    expect(setup(100, 100).hasAttribute('title')).toBe(false);
  });
});
