import en from './en.json';

type Messages = typeof en;

/** Dotted paths to leaf values (strings or `{ one, other }` plural objects). */
type Leaf = string | { one: string; other: string };
type Paths<T, P extends string = ''> = {
  [K in keyof T & string]: T[K] extends Leaf ? `${P}${K}` : Paths<T[K], `${P}${K}.`>;
}[keyof T & string];

export type MessageKey = Paths<Messages>;
export type Params = Record<string, string | number>;

const plurals = new Intl.PluralRules('en');

function lookup(key: string): Leaf | undefined {
  let node: unknown = en;
  for (const part of key.split('.')) {
    if (typeof node !== 'object' || node === null) return undefined;
    node = (node as Record<string, unknown>)[part];
  }
  if (typeof node === 'string') return node;
  if (typeof node === 'object' && node !== null && 'other' in node) return node as Leaf;
  return undefined;
}

/**
 * Looks up a user-facing string. Supports `{name}` interpolation and `one` / `other` plural
 * forms (selected by the `count` param). Unknown keys return the key itself.
 */
export function t(key: MessageKey, params?: Params): string {
  const entry = lookup(key);
  if (entry === undefined) return key;
  const template =
    typeof entry === 'string'
      ? entry
      : plurals.select(Number(params?.count ?? 0)) === 'one'
        ? entry.one
        : entry.other;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    params && name in params ? String(params[name]) : match
  );
}
