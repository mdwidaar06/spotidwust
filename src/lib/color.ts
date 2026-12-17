// Picks a vivid, readable colour from cover art, for colour-matched headers
// and the "accent from album art" option. Runs on a 32×32 copy of the image.
const cache = new Map<string, string | null>();

function toHex(r: number, g: number, b: number) {
  return '#' + [r, g, b].map((v) => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, '0')).join('');
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h / 6, s, l];
}

function hslToHex(h: number, s: number, l: number) {
  const f = (n: number) => {
    const k = (n + h * 12) % 12;
    const a = s * Math.min(l, 1 - l);
    return 255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)));
  };
  return toHex(f(0), f(8), f(4));
}

/** Pure function over RGBA pixels, exported for tests. */
export function pickColor(data: Uint8ClampedArray | number[]): string | null {
  // Bucket hues and weight each pixel by how colourful it is.
  const buckets = new Map<number, { w: number; r: number; g: number; b: number }>();
  let grey = { w: 0, r: 0, g: 0, b: 0 };
  for (let i = 0; i + 3 < data.length; i += 4) {
    const [r, g, b, a] = [data[i], data[i + 1], data[i + 2], data[i + 3]];
    if (a < 128) continue;
    const [h, s, l] = rgbToHsl(r, g, b);
    if (l < 0.08 || l > 0.94) continue;
    if (s < 0.18) { grey = { w: grey.w + 1, r: grey.r + r, g: grey.g + g, b: grey.b + b }; continue; }
    const key = Math.round(h * 18) % 18;
    const w = s * (1 - Math.abs(l - 0.5));
    const cur = buckets.get(key) ?? { w: 0, r: 0, g: 0, b: 0 };
    buckets.set(key, { w: cur.w + w, r: cur.r + r * w, g: cur.g + g * w, b: cur.b + b * w });
  }
  let best: { w: number; r: number; g: number; b: number } | null = null;
  for (const v of buckets.values()) if (!best || v.w > best.w) best = v;
  if (!best || best.w < 0.6) {
    if (!grey.w) return null;
    return toHex(grey.r / grey.w, grey.g / grey.w, grey.b / grey.w);
  }
  const [h, s, l] = rgbToHsl(best.r / best.w, best.g / best.w, best.b / best.w);
  // Keep it vivid but not neon, and light enough to read on dark panels.
  return hslToHex(h, Math.min(0.85, Math.max(0.45, s)), Math.min(0.62, Math.max(0.45, l)));
}

export function coverColor(url: string | null | undefined): Promise<string | null> {
  if (!url) return Promise.resolve(null);
  if (cache.has(url)) return Promise.resolve(cache.get(url)!);
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.decoding = 'async';
    img.onload = () => {
      try {
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 32;
        const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
        ctx.drawImage(img, 0, 0, 32, 32);
        const color = pickColor(ctx.getImageData(0, 0, 32, 32).data);
        cache.set(url, color);
        resolve(color);
      } catch {
        cache.set(url, null);
        resolve(null);
      }
    };
    img.onerror = () => { cache.set(url, null); resolve(null); };
    img.src = url;
  });
}
