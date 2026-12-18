import nido from './nido.svg';
import ollama from './ollama.svg';
import openaiCompatible from './openai-compatible.svg';

/** What a provider logo can show: Nido's own runtime or one of the provider kinds. */
export type LogoKind = 'nido' | 'ollama' | 'openai-compatible';

/**
 * One file per logo. These are original, simplified glyphs drawn for Nido, not the brands'
 * artwork. To use official artwork, drop the SVG next to its glyph, import it here and set
 * `tint: false` so it keeps its own colours instead of following the text colour.
 */
export const providerLogos: Record<LogoKind, { src: string; tint: boolean }> = {
  nido: { src: nido, tint: true },
  ollama: { src: ollama, tint: true },
  'openai-compatible': { src: openaiCompatible, tint: true }
};
