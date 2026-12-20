/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { errorMessage } from './errors';
import { t, type MessageKey } from './t';

describe('t()', () => {
  it('returns plain strings', () => {
    expect(t('chat.greeting')).toBe('What can I help you with?');
  });

  it('interpolates params and leaves unknown placeholders intact', () => {
    expect(t('sidebar.runtime.ready', { model: 'Qwen3 8B' })).toBe('Qwen3 8B · Ready');
    expect(t('sidebar.runtime.ready')).toBe('{model} · Ready');
  });

  it('returns the key for unknown entries', () => {
    expect(t('does.not.exist' as MessageKey)).toBe('does.not.exist');
    expect(t('sidebar.groups' as MessageKey)).toBe('sidebar.groups');
  });
});

describe('errorMessage()', () => {
  it('explains a rejected large file', () => {
    expect(errorMessage({ code: 'DownloadFailed', details: 'large_file_rejected' })).toMatch(
      /split variant/
    );
  });
  it('explains a locked model file', () => {
    expect(errorMessage({ code: 'Io', details: 'model_file_in_use' })).toMatch(
      /model file is in use/i
    );
  });
  it('maps the OutOfMemory code to the actionable message from the spec', () => {
    expect(errorMessage({ code: 'OutOfMemory' })).toBe(
      'Not enough memory for this model. Choose a smaller variant (Balanced or lower) or a shorter context length.'
    );
  });

  it('has a message for every ErrorCode generated from Rust', () => {
    const source = readFileSync(join(__dirname, '../api/types/ErrorCode.ts'), 'utf8');
    const codes = [...source.matchAll(/"(\w+)"/g)].map((m) => m[1]);
    expect(codes.length).toBeGreaterThan(10);
    for (const code of codes) {
      expect(t(`errors.${code}` as MessageKey), code).not.toBe(`errors.${code}`);
    }
  });

  it('falls back to the generic message', () => {
    expect(errorMessage({ code: 'Nope' as never })).toBe(
      'Something unexpected went wrong. Try again; if it keeps happening, open the logs from Settings.'
    );
  });
});
