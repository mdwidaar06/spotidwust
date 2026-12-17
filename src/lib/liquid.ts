// Liquid glass: real refraction, not just blur. Each element gets its own SVG
// filter whose displacement map is shaped like a rounded lens: flat in the
// middle, curving at the rim, so anything passing behind the edge bends and
// stretches (with a touch of colour fringing) before it's blurred.
//
// Chromium (the Windows WebView2) supports SVG filters in `backdrop-filter`.
// Elsewhere the element keeps its plain frosted blur.

let host: SVGSVGElement | null = null;
let counter = 0;
const NS = 'http://www.w3.org/2000/svg';

export function liquidSupported(): boolean {
  return typeof CSS !== 'undefined' && CSS.supports('backdrop-filter', 'url(#x)') && /Chrome|Edg/.test(navigator.userAgent);
}

function svgHost(): SVGSVGElement {
  if (host?.isConnected) return host;
  host = document.createElementNS(NS, 'svg');
  host.setAttribute('aria-hidden', 'true');
  host.setAttribute('width', '0');
  host.setAttribute('height', '0');
  host.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;pointer-events:none';
  document.body.appendChild(host);
  return host;
}

/**
 * Displacement map for a rounded rectangle. Red/green hold the x/y offset
 * (128 = none). Inside the bezel the offset points toward the centre, growing
 * with a squircle-like curve toward the edge, so the rim samples from further
 * in: the background looks bent and magnified at the border.
 */
function lensMap(w: number, h: number, radius: number, bezel: number): string {
  // Draw at half resolution: the map is smooth and the filter scales it up.
  const k = 0.5;
  const cw = Math.max(2, Math.round(w * k)), ch = Math.max(2, Math.round(h * k));
  const c = document.createElement('canvas');
  c.width = cw; c.height = ch;
  const ctx = c.getContext('2d')!;
  const img = ctx.createImageData(cw, ch);
  const r = Math.min(radius, w / 2, h / 2);
  for (let py = 0; py < ch; py++) {
    for (let px = 0; px < cw; px++) {
      const x = (px + 0.5) / k, y = (py + 0.5) / k;
      // Signed distance to the rounded rect edge (positive inside) and its inward normal.
      const qx = Math.abs(x - w / 2) - (w / 2 - r), qy = Math.abs(y - h / 2) - (h / 2 - r);
      let d: number, nx: number, ny: number;
      if (qx > 0 && qy > 0) {
        const len = Math.hypot(qx, qy) || 1;
        d = r - len; nx = qx / len; ny = qy / len;
      } else if (qx > qy) { d = r - qx; nx = 1; ny = 0; } else { d = r - qy; nx = 0; ny = 1; }
      nx *= x < w / 2 ? 1 : -1; ny *= y < h / 2 ? 1 : -1; // point inward
      const t = Math.max(0, Math.min(1, 1 - d / bezel));
      const m = t * t * (3 - 2 * t) * t; // soft start, strong at the rim
      const i = (py * cw + px) * 4;
      img.data[i] = 128 + nx * m * 127;
      img.data[i + 1] = 128 + ny * m * 127;
      img.data[i + 2] = 128;
      img.data[i + 3] = 255;
    }
  }
  ctx.putImageData(img, 0, 0);
  return c.toDataURL();
}

function el<K extends string>(tag: K, attrs: Record<string, string | number>, parent?: Element) {
  const e = document.createElementNS(NS, tag);
  for (const [a, v] of Object.entries(attrs)) e.setAttribute(a, String(v));
  parent?.appendChild(e);
  return e;
}

export interface LiquidOptions {
  /** How far the rim bends the background, in px. */
  depth?: number;
  /** Width of the curved rim, in px. */
  bezel?: number;
  blur?: number;
  saturate?: number;
  /** Corner radius; read from the element's CSS when left out. */
  radius?: number;
  disabled?: boolean;
}

export function liquid(node: HTMLElement, opts: LiquidOptions = {}) {
  if (!liquidSupported()) return {};
  const id = `liquid-${++counter}`;
  let o = opts;
  const filter = el('filter', { id, 'color-interpolation-filters': 'sRGB', filterUnits: 'userSpaceOnUse', x: 0, y: 0 });
  const blur = el('feGaussianBlur', { in: 'SourceGraphic', stdDeviation: 0, edgeMode: 'duplicate', result: 'blur' }, filter);
  const map = el('feImage', { x: 0, y: 0, preserveAspectRatio: 'none', result: 'map' }, filter);
  // Three slightly different bends, one per colour channel: subtle chromatic edge.
  const disp = ['R', 'G', 'B'].map((ch, i) => {
    const d = el('feDisplacementMap', { in: 'blur', in2: 'map', xChannelSelector: 'R', yChannelSelector: 'G', result: `d${ch}` }, filter);
    const keep = ['1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0', '0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0', '0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0'][i];
    el('feColorMatrix', { in: `d${ch}`, type: 'matrix', values: keep, result: `c${ch}` }, filter);
    return d;
  });
  el('feBlend', { in: 'cR', in2: 'cG', mode: 'screen', result: 'rg' }, filter);
  el('feBlend', { in: 'rg', in2: 'cB', mode: 'screen', result: 'rgb' }, filter);
  const sat = el('feColorMatrix', { in: 'rgb', type: 'saturate', values: 1.6 }, filter);
  svgHost().appendChild(filter);

  let lastKey = '';
  let timer = 0;
  const build = () => {
    if (o.disabled || document.documentElement.dataset.refraction === 'off') { node.style.removeProperty('backdrop-filter'); node.style.removeProperty('-webkit-backdrop-filter'); lastKey = ''; return; }
    const w = Math.round(node.offsetWidth), h = Math.round(node.offsetHeight);
    if (w < 4 || h < 4) return;
    const radius = o.radius ?? (parseFloat(getComputedStyle(node).borderTopLeftRadius) || 0);
    const bezel = Math.min(o.bezel ?? 22, w / 2, h / 2);
    const depth = o.depth ?? 34;
    const key = `${w}x${h}r${radius}b${bezel}d${depth}`;
    filter.setAttribute('width', String(w));
    filter.setAttribute('height', String(h));
    // Blur first (from the Glass blur setting), then bend: the bend stays crisp.
    const cssBlur = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--liquid-blur')) || 6;
    blur.setAttribute('stdDeviation', String(o.blur ?? cssBlur));
    sat.setAttribute('values', String(o.saturate ?? 1.6));
    disp.forEach((d, i) => d.setAttribute('scale', String(depth * (1 - i * 0.06))));
    if (key !== lastKey) {
      map.setAttribute('width', String(w));
      map.setAttribute('height', String(h));
      map.setAttribute('href', lensMap(w, h, radius, bezel));
      lastKey = key;
    }
    const value = `url(#${id})`;
    node.style.setProperty('backdrop-filter', value);
    node.style.setProperty('-webkit-backdrop-filter', value);
  };
  const ro = new ResizeObserver(() => { clearTimeout(timer); timer = window.setTimeout(build, 60); });
  ro.observe(node);
  build();
  // Rebuild when the theme changes (blur setting, layout).
  const mo = new MutationObserver(() => build());
  mo.observe(document.documentElement, { attributes: true, attributeFilter: ['style', 'data-layout', 'data-refraction'] });
  return {
    update(next: LiquidOptions) { o = next; lastKey = ''; build(); },
    destroy() { ro.disconnect(); mo.disconnect(); clearTimeout(timer); filter.remove(); node.style.removeProperty('backdrop-filter'); node.style.removeProperty('-webkit-backdrop-filter'); },
  };
}
