// Applies the layout, appearance, accent, window effect and every appearance
// preference (Settings → Appearance) as CSS variables on <html>.
import { getCurrentWindow, Effect } from '@tauri-apps/api/window';
import type { Settings } from './types';

export type Density = 'compact' | 'comfortable' | 'spacious';
export type FontChoice = 'system' | 'rounded' | 'serif' | 'mono' | 'condensed';
export type Backdrop = 'art' | 'gradient' | 'plain';

/** Interface-only preferences, stored in settings.json under "ui". */
export interface UiPrefs {
  /** "album" takes the accent from the current song's cover art. */
  accentMode: 'custom' | 'album';
  classicAccent: string;
  /** Glass: background blur in px. */
  blur: number;
  /** Glass: panel opacity 0.15..0.95. */
  opacity: number;
  /** Corner roundness in px for big panels; small elements scale with it. */
  radius: number;
  density: Density;
  /** Interface size, 0.85..1.3. */
  scale: number;
  font: FontChoice;
  /** Glass: what shows behind the panels. "plain" is a faint drifting hue of the album colour. */
  backdrop: Backdrop;
  /** How strongly the album art tints the window, 0..1. */
  glow: number;
  /** Colour-matched gradients behind album, playlist and artist headers. */
  headerColor: boolean;
  animations: boolean;
  sidebarCollapsed: boolean;
  /** Spectrum look in the player bar and Now Playing. */
  vizStyle: 'bars' | 'mirror' | 'glow';
  customCss: string;
  themePreset: string;
  /** Glass: real refraction at the edges of the player bar, search and menus. */
  refraction: boolean;
  /** Title bar search: always a field, or a button that opens into one. */
  searchBar: 'full' | 'compact';
}

export const defaultPrefs: UiPrefs = {
  accentMode: 'custom',
  classicAccent: '#1ed760',
  blur: 46,
  opacity: 0.4,
  radius: 22,
  density: 'comfortable',
  scale: 1,
  font: 'system',
  backdrop: 'plain',
  glow: 0.35,
  headerColor: true,
  animations: true,
  sidebarCollapsed: false,
  vizStyle: 'glow',
  customCss: '',
  themePreset: 'liquid',
  refraction: true,
  searchBar: 'full',
};

export function prefsOf(s: Settings | null | undefined): UiPrefs {
  return { ...defaultPrefs, ...((s?.ui ?? {}) as Partial<UiPrefs>) };
}

export interface ThemePreset {
  id: string;
  name: string;
  layout: Settings['layout'];
  appearance: 'dark' | 'light';
  accent: string;
  prefs: Partial<UiPrefs>;
  /** Swatch colours for the picker. */
  swatch: [string, string];
}

export const themePresets: ThemePreset[] = [
  { id: 'liquid', name: 'Liquid Glass', layout: 'glass', appearance: 'dark', accent: '#fa2d48', prefs: { blur: 46, opacity: 0.4, radius: 22, backdrop: 'plain', glow: 0.35, font: 'system' }, swatch: ['#2a1630', '#fa2d48'] },
  { id: 'aurora', name: 'Aurora', layout: 'glass', appearance: 'dark', accent: '#4ee6b5', prefs: { blur: 48, opacity: 0.42, radius: 26, backdrop: 'gradient', glow: 0.45, font: 'rounded' }, swatch: ['#0b2a3a', '#4ee6b5'] },
  { id: 'sunset', name: 'Sunset', layout: 'glass', appearance: 'dark', accent: '#ff8a3d', prefs: { blur: 40, opacity: 0.5, radius: 24, backdrop: 'gradient', glow: 0.5, font: 'system' }, swatch: ['#3a1622', '#ff8a3d'] },
  { id: 'midnight', name: 'Midnight', layout: 'glass', appearance: 'dark', accent: '#7c8cff', prefs: { blur: 24, opacity: 0.78, radius: 16, backdrop: 'plain', glow: 0.15, font: 'system' }, swatch: ['#0d0f1a', '#7c8cff'] },
  { id: 'paper', name: 'Paper', layout: 'glass', appearance: 'light', accent: '#0a84ff', prefs: { blur: 30, opacity: 0.7, radius: 18, backdrop: 'gradient', glow: 0.2, font: 'system' }, swatch: ['#f2f2f7', '#0a84ff'] },
  { id: 'blossom', name: 'Blossom', layout: 'glass', appearance: 'light', accent: '#e0457b', prefs: { blur: 44, opacity: 0.55, radius: 28, backdrop: 'gradient', glow: 0.4, font: 'rounded' }, swatch: ['#ffe3ea', '#e0457b'] },
  { id: 'mono', name: 'Mono', layout: 'glass', appearance: 'dark', accent: '#f5f5f7', prefs: { blur: 20, opacity: 0.85, radius: 10, backdrop: 'plain', glow: 0, font: 'mono' }, swatch: ['#111111', '#f5f5f7'] },
  { id: 'classic', name: 'Classic', layout: 'classic', appearance: 'dark', accent: '#fa2d48', prefs: { classicAccent: '#1ed760', radius: 8, font: 'system' }, swatch: ['#121212', '#1ed760'] },
];

export const accentSwatches = ['#fa2d48', '#ff8a3d', '#ffcc00', '#34c759', '#1ed760', '#4ee6b5', '#32ade6', '#0a84ff', '#7c8cff', '#af52de', '#e0457b', '#f5f5f7'];

const FONTS: Record<FontChoice, [string, string]> = {
  system: ["'Segoe UI Variable Text', 'Segoe UI', -apple-system, 'SF Pro Text', Inter, system-ui, sans-serif", "'Segoe UI Variable Display', 'Segoe UI', -apple-system, 'SF Pro Display', Inter, system-ui, sans-serif"],
  rounded: ["'Nunito', 'Varela Round', 'SF Pro Rounded', ui-rounded, 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif", "'Nunito', 'SF Pro Rounded', ui-rounded, 'Segoe UI Variable Display', 'Segoe UI', system-ui, sans-serif"],
  serif: ["'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif", "'Georgia', 'Cambria', 'Iowan Old Style', ui-serif, serif"],
  mono: ["'Cascadia Code', 'Cascadia Mono', 'JetBrains Mono', Consolas, ui-monospace, monospace", "'Cascadia Code', 'Cascadia Mono', Consolas, ui-monospace, monospace"],
  condensed: ["'Bahnschrift', 'Segoe UI Variable Small', 'Arial Narrow', system-ui, sans-serif", "'Bahnschrift SemiBold Condensed', 'Bahnschrift', 'Arial Narrow', system-ui, sans-serif"],
};
const DENSITY: Record<Density, { row: number; gap: number; pad: number }> = {
  compact: { row: 44, gap: 6, pad: 18 },
  comfortable: { row: 56, gap: 10, pad: 28 },
  spacious: { row: 64, gap: 14, pad: 36 },
};

const clamp = (v: number, lo: number, hi: number, fallback: number) => (Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : fallback);

/** Text colour that reads on a given background colour. */
export function textOn(hex: string): string {
  const m = hex.replace('#', '').match(/^([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i);
  if (!m) return '#fff';
  const [r, g, b] = m.slice(1).map((x) => parseInt(x, 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.45 ? '#000' : '#fff';
}

let dynamicAccent: string | null = null;
/**
 * Called with the current cover's colour. The player bar, the visualisers and
 * the faint window hue always follow it (as --album); with accentMode "album"
 * the whole app's accent follows it too.
 */
export function setDynamicAccent(color: string | null, s: Settings | null) {
  dynamicAccent = color;
  if (s) applyTheme(s);
}

export function applyTheme(s: Settings) {
  const root = document.documentElement;
  const p = prefsOf(s);
  root.dataset.layout = s.layout;
  const dark = s.appearance === 'system' ? matchMedia('(prefers-color-scheme: dark)').matches : s.appearance === 'dark';
  root.dataset.appearance = dark ? 'dark' : 'light';
  root.dataset.backdrop = p.backdrop;
  root.dataset.animations = p.animations ? 'on' : 'off';
  root.dataset.sidebar = p.sidebarCollapsed ? 'collapsed' : 'full';
  root.dataset.viz = p.vizStyle;
  root.dataset.refraction = p.refraction && s.layout === 'glass' ? 'on' : 'off';

  const chosen = s.layout === 'glass' ? s.accent || '#fa2d48' : p.classicAccent || '#1ed760';
  const accent = p.accentMode === 'album' && dynamicAccent ? dynamicAccent : chosen;
  const set = (k: string, v: string) => root.style.setProperty(k, v);
  set('--accent', accent);
  set('--accent-text', textOn(accent));
  const album = dynamicAccent ?? accent;
  set('--album', album);
  set('--album-text', textOn(album));

  const [font, display] = FONTS[p.font] ?? FONTS.system;
  set('--font', font);
  set('--font-display', s.layout === 'classic' && p.font === 'system' ? font : display);

  const d = DENSITY[p.density] ?? DENSITY.comfortable;
  set('--row-h', `${d.row}px`);
  set('--page-pad', `${d.pad}px`);

  const radius = clamp(p.radius, 0, 32, 22);
  set('--radius', `${radius}px`);
  set('--radius-sm', `${Math.round(radius * 0.55)}px`);

  if (s.layout === 'glass') {
    set('--gap', `${d.gap}px`);
    const blur = clamp(p.blur, 0, 80, 36);
    set('--blur', blur ? `blur(${blur}px) saturate(185%)` : 'none');
    // Liquid glass stays clearer than frosted panels so the bending shows.
    set('--liquid-blur', String(Math.round(blur * 0.12 * 10) / 10));
    const op = clamp(p.opacity, 0.15, 0.95, 0.52);
    set('--surface', dark ? `rgba(28, 28, 32, ${op})` : `rgba(255, 255, 255, ${op})`);
    set('--surface-strong', dark ? `rgba(36, 36, 42, ${Math.min(0.97, op + 0.26)})` : `rgba(255, 255, 255, ${Math.min(0.97, op + 0.25)})`);
  } else {
    for (const k of ['--gap', '--blur', '--surface', '--surface-strong']) root.style.removeProperty(k);
  }
  set('--glow', String(clamp(p.glow, 0, 1, 0.35)));
  // The mini player is drawn at whole-pixel scales, so interface size doesn't apply there.
  root.style.setProperty('zoom', root.dataset.mini === '1' ? '1' : String(clamp(p.scale, 0.8, 1.4, 1)));

  let style = document.getElementById('spotidwid-custom-css') as HTMLStyleElement | null;
  if (!style) {
    style = document.createElement('style');
    style.id = 'spotidwid-custom-css';
    document.head.appendChild(style);
  }
  // Plain CSS only: no @import, so custom styles can't load anything from the network.
  style.textContent = (p.customCss ?? '').replace(/@import[^;]*;?/gi, '');
}

export async function applyWindowEffect(effect: Settings['window_effect']) {
  const win = getCurrentWindow();
  try {
    if (effect === 'none') await win.clearEffects();
    else await win.setEffects({ effects: [effect === 'acrylic' ? Effect.Acrylic : Effect.Mica] });
  } catch {
    // Not every Windows version (or other OS) supports every effect; the CSS background still works.
  }
  document.documentElement.dataset.effect = effect;
}
