import { describe, expect, it } from 'vitest';
import { quantQuality, speedFeel } from './quant';

describe('quantQuality', () => {
  it('maps quant codes to plain tiers', () => {
    expect(quantQuality('F16')).toBe('full');
    expect(quantQuality('BF16')).toBe('full');
    expect(quantQuality('Q8_0')).toBe('nearFull');
    expect(quantQuality('Q6_K')).toBe('high');
    expect(quantQuality('Q5_K_M')).toBe('high');
    expect(quantQuality('Q4_K_M')).toBe('balanced');
    expect(quantQuality('IQ4_XS')).toBe('balanced');
    expect(quantQuality('MXFP4')).toBe('balanced');
    expect(quantQuality('Q3_K_M')).toBe('reduced');
    expect(quantQuality('Q2_K')).toBe('lowest');
    expect(quantQuality('IQ1_S')).toBe('lowest');
    expect(quantQuality('weird')).toBeNull();
  });
});

describe('speedFeel', () => {
  it('reads speeds the way a chat feels', () => {
    expect(speedFeel(null)).toBeNull();
    expect(speedFeel(35)).toBe('fast');
    expect(speedFeel(20)).toBe('fast');
    expect(speedFeel(12)).toBe('usable');
    expect(speedFeel(4)).toBe('slow');
  });
});
