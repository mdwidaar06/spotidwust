// Applies the layout, appearance, accent and window effect from settings.
import { getCurrentWindow, Effect } from '@tauri-apps/api/window';
import type { Settings } from './types';

export function applyTheme(s: Settings) {
  const root = document.documentElement;
  root.dataset.layout = s.layout;
  const dark = s.appearance === 'system' ? matchMedia('(prefers-color-scheme: dark)').matches : s.appearance === 'dark';
  root.dataset.appearance = dark ? 'dark' : 'light';
  if (s.layout === 'glass') root.style.setProperty('--accent', s.accent || '#fa2d48');
  else root.style.removeProperty('--accent');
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
