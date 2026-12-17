// Equalizer presets and the response curve drawn behind the sliders. The
// curve uses the same RBJ filters as the Rust core (src-tauri/src/eq.rs).
import type { EqSettings } from './types';

export const FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
export const freqLabel = (f: number) => (f >= 1000 ? `${f / 1000}k` : String(f));

export const EQ_PRESETS: { id: string; name: string; bands: number[]; preamp?: number }[] = [
  { id: 'flat', name: 'Flat', bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  { id: 'bass-boost', name: 'Bass boost', bands: [6, 5, 4, 2, 0.5, 0, 0, 0, 0, 0], preamp: -4 },
  { id: 'bass-reducer', name: 'Bass reducer', bands: [-6, -5, -4, -2, -0.5, 0, 0, 0, 0, 0] },
  { id: 'treble-boost', name: 'Treble boost', bands: [0, 0, 0, 0, 0, 0.5, 2, 4, 5, 6], preamp: -4 },
  { id: 'vocal', name: 'Vocal', bands: [-2, -2, -1, 1, 3, 3.5, 3, 1.5, 0, -1], preamp: -2 },
  { id: 'rock', name: 'Rock', bands: [4.5, 3.5, 2, 0, -1, -0.5, 1, 2.5, 3.5, 4], preamp: -3 },
  { id: 'pop', name: 'Pop', bands: [-1, 0, 1.5, 3, 3.5, 2.5, 1, 0, -0.5, -1], preamp: -2 },
  { id: 'electronic', name: 'Electronic', bands: [5, 4, 1.5, 0, -1.5, 1, 0.5, 1.5, 4, 5], preamp: -4 },
  { id: 'hip-hop', name: 'Hip-hop', bands: [5, 4.5, 2, 3, -1, -1, 1, -0.5, 2, 3], preamp: -4 },
  { id: 'jazz', name: 'Jazz', bands: [3, 2, 1, 2, -1.5, -1.5, 0, 1, 2, 3], preamp: -2 },
  { id: 'classical', name: 'Classical', bands: [4, 3, 2.5, 1.5, -1, -1, 0, 2, 3, 3.5], preamp: -3 },
  { id: 'acoustic', name: 'Acoustic', bands: [4, 3.5, 2.5, 1, 1.5, 1.5, 2.5, 3, 2.5, 1.5], preamp: -3 },
  { id: 'loudness', name: 'Loudness', bands: [5, 3.5, 0, 0, -2, 0, -1, -4, 4, 1.5], preamp: -3 },
  { id: 'late-night', name: 'Late night', bands: [-3, -2, 0, 1.5, 2, 2, 1.5, 0, -2, -3] },
  { id: 'small-speakers', name: 'Small speakers', bands: [5.5, 4.5, 3.5, 2, 1, 0, -1, -2, -2.5, -3], preamp: -4 },
];

export const flatEq = (): EqSettings => ({ enabled: false, bands: Array(10).fill(0), preamp: 0, preset: 'flat' });

/** Magnitude in dB of the whole filter chain at `freq`. */
export function responseDb(bands: number[], preamp: number, freq: number): number {
  const fs = 44100, Q = 1.1;
  let total = preamp;
  bands.forEach((gain, i) => {
    if (!gain) return;
    const A = 10 ** (gain / 40);
    const w0 = (2 * Math.PI * Math.min(FREQS[i], fs * 0.45)) / fs;
    const sin = Math.sin(w0), cos = Math.cos(w0), alpha = sin / (2 * Q);
    let b0, b1, b2, a0, a1, a2;
    if (i === 0 || i === 9) {
      const s = 2 * Math.sqrt(A) * alpha, sign = i === 0 ? 1 : -1;
      b0 = A * ((A + 1) - sign * (A - 1) * cos + s);
      b1 = sign * 2 * A * ((A - 1) - sign * (A + 1) * cos);
      b2 = A * ((A + 1) - sign * (A - 1) * cos - s);
      a0 = (A + 1) + sign * (A - 1) * cos + s;
      a1 = -sign * 2 * ((A - 1) + sign * (A + 1) * cos);
      a2 = (A + 1) + sign * (A - 1) * cos - s;
    } else {
      b0 = 1 + alpha * A; b1 = -2 * cos; b2 = 1 - alpha * A; a0 = 1 + alpha / A; a1 = -2 * cos; a2 = 1 - alpha / A;
    }
    const w = (2 * Math.PI * freq) / fs;
    const re = (c0: number, c1: number, c2: number) => c0 + c1 * Math.cos(w) + c2 * Math.cos(2 * w);
    const im = (c1: number, c2: number) => -(c1 * Math.sin(w) + c2 * Math.sin(2 * w));
    const num = Math.hypot(re(b0, b1, b2), im(b1, b2));
    const den = Math.hypot(re(a0, a1, a2), im(a1, a2));
    total += 20 * Math.log10(num / den);
  });
  return total;
}
