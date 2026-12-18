import { resolveLanguage } from './highlight';

export interface CodeSnippet {
  code: string;
  language: string;
  filename?: string;
}

export const MAX_SOURCE_BYTES = 256 * 1024;

const extensions: Record<string, string> = {
  cjs: 'js',
  mts: 'ts',
  cts: 'ts',
  h: 'c',
  hpp: 'cpp',
  cc: 'cpp',
  cxx: 'cpp',
  htm: 'html',
  kts: 'kotlin',
  patch: 'diff'
};

export async function readSourceFile(file: File): Promise<CodeSnippet> {
  if (file.size > MAX_SOURCE_BYTES) throw new Error('size');
  const code = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
  for (const char of code) {
    const point = char.charCodeAt(0);
    if (point < 32 && !'\t\n\r'.includes(char)) throw new Error('text');
  }
  if (!code.trim()) throw new Error('text');
  const extension = file.name.split('.').at(-1)?.toLowerCase() ?? '';
  const language =
    resolveLanguage(Object.hasOwn(extensions, extension) ? extensions[extension] : extension) ??
    inferLanguage(code);
  return { code, language, filename: file.name };
}

function inferLanguage(code: string): string {
  if (/^\s*fn\s+\w+\s*\(|^\s*use\s+\w+::|^\s*impl\s+\w+/m.test(code)) return 'rust';
  if (/^\s*(?:async\s+)?def\s+\w+\s*\(.*:\s*$|^#!.*\bpython\b/m.test(code)) return 'python';
  if (/^\s*package\s+\w+\s*$\s+(?:import|func)\b/m.test(code)) return 'go';
  if (/^\s*#\s*include[ \t]*[<"]/m.test(code)) return 'c';
  if (/^\s*<(?:!doctype html|html|div|script|section)\b/i.test(code)) return 'html';
  if (/^\s*(?:export\s+)?(?:type|interface)\s+\w+/m.test(code)) return 'typescript';
  if (/^\s*(?:(?:export|async)\s+)*(?:const|let|function|class)\s+\w+/m.test(code))
    return 'javascript';
  if (/^#!.*\b(?:bash|zsh|sh)\b/m.test(code)) return 'bash';
  return 'text';
}

/** Keep short and ordinary prose pastes in the textarea. */
export function snippetFromPaste(value: string): CodeSnippet | null {
  const pasted = value.trim();
  if (pasted.length < 120 && pasted.split('\n').length < 8) return null;
  const fenced = /^(`{3,}|~{3,})([^\n]*)\n([\s\S]*)\n\1[ \t]*$/.exec(pasted);
  if (fenced) {
    const code = fenced[3]!;
    return { code, language: resolveLanguage(fenced[2]) ?? inferLanguage(code) };
  }
  const language = inferLanguage(pasted);
  if (language === 'text') {
    if (!/^[[{]/.test(pasted)) return null;
    try {
      JSON.parse(pasted);
      return { code: value, language: 'json' };
    } catch {
      return null;
    }
  }
  return value.includes('\n') ? { code: value, language } : null;
}

function encodeSnippet({ code, language, filename }: CodeSnippet): string {
  const fenceLength = (code.match(/`+/g) ?? []).reduce(
    (longest, match) => Math.max(longest, match.length + 1),
    3
  );
  const fence = '`'.repeat(fenceLength);
  return `${fence}${language} nido-snippet=${encodeURIComponent(filename ?? '')}\n${code}\n${fence}`;
}

/** Keep snippets in the user message itself so models, history and exports share the source. */
export function composeSnippetMessage(text: string, snippets: readonly CodeSnippet[]): string {
  if (!snippets.length) return text;
  return [text.trim(), ...snippets.map(encodeSnippet)].filter(Boolean).join('\n\n');
}

export function readSnippetMessage(content: string): { text: string; snippets: CodeSnippet[] } {
  const start = /^(\x60{3,})([a-z]+) nido-snippet=([^\n]*)\n/gm;
  for (const first of content.matchAll(start)) {
    const snippets: CodeSnippet[] = [];
    let next: RegExpExecArray | null = first;
    while (next) {
      const bodyStart = next.index + next[0].length;
      const fenceEnd = content.indexOf(`\n${next[1]}`, bodyStart);
      if (fenceEnd < 0) break;
      try {
        const filename = decodeURIComponent(next[3]!);
        snippets.push({
          code: content.slice(bodyStart, fenceEnd),
          language: next[2]!,
          ...(filename ? { filename } : {})
        });
      } catch {
        break;
      }
      const end = fenceEnd + 1 + next[1]!.length;
      if (end === content.length) {
        return { text: content.slice(0, first.index).trimEnd(), snippets };
      }
      if (!content.startsWith('\n\n', end)) break;
      start.lastIndex = end + 2;
      next = start.exec(content);
      if (!next || next.index !== end + 2) break;
    }
  }
  return { text: content, snippets: [] };
}
