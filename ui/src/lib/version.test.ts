import { describe, expect, it } from 'vitest';
import { LLAMA_CPP_VERSION, appTitle } from './version';

describe('appTitle', () => {
  it('returns the app name by default', () => {
    expect(appTitle()).toBe('Nido');
  });

  it('appends a suffix', () => {
    expect(appTitle('Chats')).toBe('Nido - Chats');
  });
});

describe('LLAMA_CPP_VERSION', () => {
  it('comes from llama.cpp.version', () => {
    expect(LLAMA_CPP_VERSION).toMatch(/^b\d+$/);
  });
});
