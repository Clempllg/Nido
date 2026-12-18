import type { GenerationOptions, Preset } from '#lib/api';

/** Sampling values of the built-in presets (SPEC 4.7), used to label stored answers. */
const presets: Record<Exclude<Preset, 'custom'>, [number, number, number, number, number]> = {
  precise: [0.2, 0.9, 40, 0.05, 1.05],
  balanced: [0.7, 0.95, 40, 0.05, 1.1],
  creative: [1.0, 0.98, 100, 0.02, 1.1]
};

/** The preset whose sampling values match `options`, or `custom`. */
export function presetOf(options: GenerationOptions): Preset {
  const values = [
    options.temperature,
    options.topP,
    options.topK,
    options.minP,
    options.repeatPenalty
  ];
  for (const [name, expected] of Object.entries(presets)) {
    if (expected.every((v, i) => Math.abs(v - values[i]!) < 1e-6)) return name as Preset;
  }
  return 'custom';
}
