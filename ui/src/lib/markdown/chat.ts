import DOMPurify from 'dompurify';
import { marked, type Token, type Tokens } from 'marked';

/** A piece of an answer: sanitized HTML or a fenced code block shown by `CodeBlock`. */
export type Block = { kind: 'html'; html: string } | { kind: 'code'; lang: string; code: string };

const FORBIDDEN_TAGS = [
  'img',
  'picture',
  'source',
  'video',
  'audio',
  'svg',
  'math',
  'style',
  'link',
  'form',
  'input',
  'button',
  'textarea',
  'select',
  'iframe',
  'object',
  'embed'
];
const ALLOWED_URI = /^(?:https:|#)/i;

function sanitize(html: string): string {
  return DOMPurify.sanitize(html, {
    FORBID_TAGS: FORBIDDEN_TAGS,
    FORBID_ATTR: ['style', 'srcset', 'src', 'target'],
    ALLOWED_URI_REGEXP: ALLOWED_URI
  });
}

function render(tokens: Token[]): string {
  const list = Object.assign([...tokens], { links: {} });
  return sanitize(marked.parser(list as Token[] & { links: Record<string, never> }));
}

/**
 * Splits model output into HTML segments and code blocks. Every piece of HTML goes through
 * DOMPurify (SPEC 10); code blocks are returned as raw text for `CodeBlock` to render.
 * Unterminated fences (streaming) are treated as code, which is what `marked` does.
 */
export function parseAnswer(source: string): Block[] {
  const tokens = marked.lexer(source, { gfm: true });
  const blocks: Block[] = [];
  let run: Token[] = [];
  const flush = () => {
    if (run.length === 0) return;
    blocks.push({ kind: 'html', html: render(run) });
    run = [];
  };
  for (const token of tokens) {
    if (token.type === 'code') {
      flush();
      const code = token as Tokens.Code;
      blocks.push({ kind: 'code', lang: code.lang ?? '', code: code.text });
    } else {
      run.push(token);
    }
  }
  flush();
  return blocks;
}
