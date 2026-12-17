import { describe, expect, it } from 'vitest';
import { pickColor } from './color';
import { textOn } from './theme';

const fill = (r: number, g: number, b: number, n = 64) => Array.from({ length: n }, () => [r, g, b, 255]).flat();

describe('cover colours', () => {
  it('finds the dominant colour of a mostly red cover', () => {
    const c = pickColor([...fill(220, 30, 40, 200), ...fill(20, 20, 20, 50)])!;
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
    expect(r).toBeGreaterThan(g + 60);
    expect(r).toBeGreaterThan(b + 60);
  });
  it('falls back to grey for colourless covers and null for empty ones', () => {
    expect(pickColor(fill(128, 128, 128))).toBe('#808080');
    expect(pickColor([])).toBeNull();
  });
  it('picks readable text', () => {
    expect(textOn('#ffffff')).toBe('#000');
    expect(textOn('#1ed760')).toBe('#000');
    expect(textOn('#2b2b8f')).toBe('#fff');
  });
});
