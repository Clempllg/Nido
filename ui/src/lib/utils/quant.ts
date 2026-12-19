/**
 * Plain-language readings of quantization codes and speeds, for people who do not know what
 * `Q4_K_M` or `t/s` mean. The codes themselves stay visible next to these labels.
 */

export type QuantQuality = 'full' | 'nearFull' | 'high' | 'balanced' | 'reduced' | 'lowest';

/** Quality tier of a GGUF quant, following the ranking in `nido-core/src/estimate/quant.rs`. */
export function quantQuality(quant: string): QuantQuality | null {
  const q = quant.toUpperCase();
  if (/^(F32|F16|BF16)$/.test(q)) return 'full';
  if (/^Q8/.test(q)) return 'nearFull';
  if (/^Q[56]/.test(q)) return 'high';
  if (/^(Q4|IQ4|MXFP4)/.test(q)) return 'balanced';
  if (/^(Q3|IQ3)/.test(q)) return 'reduced';
  if (/^(Q2|IQ2|IQ1|TQ)/.test(q)) return 'lowest';
  return null;
}

export type SpeedFeel = 'fast' | 'usable' | 'slow';

/**
 * How an estimated generation speed feels in a chat: about 20 tokens per second reads faster
 * than people do, under 8 feels like waiting.
 */
export function speedFeel(tokensPerSecond: number | null): SpeedFeel | null {
  if (tokensPerSecond === null) return null;
  if (tokensPerSecond >= 20) return 'fast';
  if (tokensPerSecond >= 8) return 'usable';
  return 'slow';
}
