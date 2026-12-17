// Classic (Winamp 2 style) skin loader. A .wsz file is a zip of BMP sprite
// sheets plus a few small text files (viscolor.txt, pledit.txt). We unzip it in
// memory and hand each image to the UI as an object URL.
import { unzipSync } from 'fflate';

export interface Skin {
  name: string;
  /** key = lowercase basename without extension ('main', 'cbuttons', ...) → object or data URL */
  images: Record<string, string>;
  /** 24 CSS colours for the visualizer */
  viscolor: string[];
  pledit: { normal: string; current: string; normalBg: string; selectedBg: string; font?: string };
}

/** A neutral built-in palette used when a skin has no viscolor.txt (or a short one). */
export const DEFAULT_VISCOLOR: string[] = [
  'rgb(0,0,0)', // 0 background
  'rgb(40,40,48)', // 1 grid dots
  // 2..17 spectrum, top (hot) → bottom (cool)
  'rgb(238,64,40)',
  'rgb(234,84,40)',
  'rgb(230,104,40)',
  'rgb(226,124,40)',
  'rgb(222,146,40)',
  'rgb(216,166,40)',
  'rgb(204,184,40)',
  'rgb(184,196,40)',
  'rgb(160,204,40)',
  'rgb(134,206,44)',
  'rgb(108,204,48)',
  'rgb(84,198,52)',
  'rgb(64,188,56)',
  'rgb(48,176,60)',
  'rgb(36,160,62)',
  'rgb(28,142,62)',
  // 18..22 oscilloscope, brightest first
  'rgb(255,255,255)',
  'rgb(214,222,230)',
  'rgb(176,188,200)',
  'rgb(138,152,168)',
  'rgb(100,116,134)',
  'rgb(200,200,210)', // 23 peak dots
];

const DEFAULT_PLEDIT: Skin['pledit'] = { normal: '#00FF00', current: '#FFFFFF', normalBg: '#000000', selectedBg: '#0000C6' };

const decode = (bytes: Uint8Array): string => {
  try {
    return new TextDecoder('windows-1252').decode(bytes);
  } catch {
    return new TextDecoder().decode(bytes);
  }
};

const clampByte = (n: number) => Math.max(0, Math.min(255, Math.round(n)));

/** Lines like `24,33,41, // comment`. Missing or broken lines fall back to the defaults. */
export function parseViscolor(text: string): string[] {
  const out = DEFAULT_VISCOLOR.slice();
  const lines = text.split(/\r?\n/);
  let i = 0;
  for (const raw of lines) {
    if (i >= 24) break;
    const line = raw.replace(/\/\/.*$/, '').trim();
    if (!line) continue;
    const nums = line.match(/-?\d+/g);
    if (nums && nums.length >= 3) {
      const [r, g, b] = nums.slice(0, 3).map((n) => clampByte(parseInt(n, 10)));
      out[i] = `rgb(${r},${g},${b})`;
    }
    i++;
  }
  return out;
}

const normColour = (v: string | undefined, fallback: string): string => {
  if (!v) return fallback;
  const hex = v.trim().replace(/^#/, '');
  if (/^[0-9a-f]{6}$/i.test(hex)) return '#' + hex.toUpperCase();
  if (/^[0-9a-f]{3}$/i.test(hex)) return '#' + hex.toUpperCase();
  return fallback;
};

/** INI file: [Text] Normal=#00FF00 Current=#FFFFFF NormalBG=#000000 SelectedBG=#0000FF Font=Arial */
export function parsePledit(text: string): Skin['pledit'] {
  const keys: Record<string, string> = {};
  let section = '';
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.replace(/[;].*$/, '').trim();
    if (!line) continue;
    const sec = line.match(/^\[(.+)\]$/);
    if (sec) {
      section = sec[1].trim().toLowerCase();
      continue;
    }
    const eq = line.indexOf('=');
    if (eq < 0) continue;
    if (section && section !== 'text') continue;
    const k = line.slice(0, eq).trim().toLowerCase();
    const v = line.slice(eq + 1).trim();
    if (!(k in keys)) keys[k] = v;
  }
  const result: Skin['pledit'] = {
    normal: normColour(keys['normal'], DEFAULT_PLEDIT.normal),
    current: normColour(keys['current'], DEFAULT_PLEDIT.current),
    normalBg: normColour(keys['normalbg'], DEFAULT_PLEDIT.normalBg),
    selectedBg: normColour(keys['selectedbg'], DEFAULT_PLEDIT.selectedBg),
  };
  if (keys['font']) result.font = keys['font'];
  return result;
}

const toBase64 = (bytes: Uint8Array): string => {
  const g = globalThis as any;
  if (typeof g.Buffer !== 'undefined') return g.Buffer.from(bytes).toString('base64');
  let s = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) s += String.fromCharCode(...bytes.subarray(i, i + chunk));
  return btoa(s);
};

function imageUrl(bytes: Uint8Array, type: string): string {
  const canBlob = typeof Blob !== 'undefined' && typeof URL !== 'undefined' && typeof (URL as any).createObjectURL === 'function';
  if (canBlob) {
    try {
      // Copy into a fresh buffer so the Blob doesn't hold the whole unzipped archive.
      return URL.createObjectURL(new Blob([bytes.slice()], { type }));
    } catch {
      /* fall through to a data URL */
    }
  }
  return `data:${type};base64,${toBase64(bytes)}`;
}

/** Parse a Winamp 2 classic skin. Throws if the archive has no main.bmp. */
export function parseWsz(buf: ArrayBuffer, name?: string): Skin {
  let files: Record<string, Uint8Array>;
  try {
    files = unzipSync(new Uint8Array(buf));
  } catch (e: any) {
    throw new Error(`Not a valid skin file (could not unzip): ${e?.message ?? e}`);
  }

  // basename (lowercase, with extension) → bytes; first match wins, Mac metadata ignored.
  const byName = new Map<string, Uint8Array>();
  for (const [path, bytes] of Object.entries(files)) {
    if (/(^|\/)__MACOSX\//i.test(path) || path.endsWith('/')) continue;
    const base = path.split(/[\\/]/).pop()!.toLowerCase();
    if (!base || base.startsWith('._')) continue;
    if (!byName.has(base)) byName.set(base, bytes);
  }

  if (!byName.has('main.bmp') && !byName.has('main.png')) {
    throw new Error('This skin has no main.bmp, so it is not a classic Winamp 2 skin.');
  }

  const images: Record<string, string> = {};
  for (const [base, bytes] of byName) {
    const m = base.match(/^(.+)\.(bmp|png)$/);
    if (!m) continue;
    const key = m[1];
    if (images[key] && m[2] === 'png') continue; // prefer the .bmp when both exist
    if (images[key]?.startsWith('blob:')) URL.revokeObjectURL(images[key]);
    images[key] = imageUrl(bytes, m[2] === 'png' ? 'image/png' : 'image/bmp');
  }

  const vis = byName.get('viscolor.txt');
  const pl = byName.get('pledit.txt');
  return {
    name: (name ?? 'Skin').replace(/\.(wsz|zip)$/i, ''),
    images,
    viscolor: vis ? parseViscolor(decode(vis)) : DEFAULT_VISCOLOR.slice(),
    pledit: pl ? parsePledit(decode(pl)) : { ...DEFAULT_PLEDIT },
  };
}

/** Release the object URLs a skin holds. */
export function disposeSkin(skin: Skin): void {
  for (const url of Object.values(skin.images)) {
    if (url.startsWith('blob:') && typeof URL !== 'undefined' && typeof URL.revokeObjectURL === 'function') URL.revokeObjectURL(url);
  }
  skin.images = {};
}
