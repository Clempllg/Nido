import { describe, expect, it } from 'vitest';
import { appTitle } from './version';

describe('appTitle', () => {
  it('returns the app name by default', () => {
    expect(appTitle()).toBe('Nido');
  });

  it('appends a suffix', () => {
    expect(appTitle('Chats')).toBe('Nido - Chats');
  });
});
