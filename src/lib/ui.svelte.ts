// App-wide interface state: navigation, toasts, context menu, theme.
import type { QueueItem, Settings } from './types';

export type Route =
  | { name: 'home' }
  | { name: 'search'; q?: string }
  | { name: 'library'; tab?: string }
  | { name: 'liked' }
  | { name: 'playlist'; id: string }
  | { name: 'album'; id: string }
  | { name: 'artist'; id: string }
  | { name: 'show'; id: string }
  | { name: 'episodes' }
  | { name: 'top' }
  | { name: 'settings' }
  | { name: 'nowplaying' };

class Ui {
  route = $state<Route>({ name: 'home' });
  back: Route[] = $state([]);
  forward: Route[] = $state([]);
  toasts = $state<{ id: number; text: string }[]>([]);
  menu = $state<{ x: number; y: number; items: QueueItem[]; context?: { playlistId?: string; owned?: boolean; index?: number; snapshot?: string; onRemoved?: () => void } } | null>(null);
  rightPanel = $state<'queue' | 'lyrics' | 'nowplaying' | 'devices' | null>('queue');
  mini = $state(false);
  settings = $state<Settings | null>(null);
  me = $state<any>(null);
  playlists = $state<any[]>([]);
  searchFocus = $state(0);

  go(route: Route) {
    if (JSON.stringify(route) === JSON.stringify(this.route)) return;
    try { localStorage.setItem('spotidwid:last-route', JSON.stringify(route)); } catch {}
    this.back = [...this.back, this.route].slice(-50);
    this.forward = [];
    this.route = route;
  }
  goBack() {
    const prev = this.back.at(-1);
    if (!prev) return;
    this.forward = [this.route, ...this.forward];
    this.back = this.back.slice(0, -1);
    this.route = prev;
  }
  goForward() {
    const next = this.forward[0];
    if (!next) return;
    this.back = [...this.back, this.route];
    this.forward = this.forward.slice(1);
    this.route = next;
  }
}

export const ui = new Ui();
let toastId = 0;
export function toast(text: string) {
  const id = ++toastId;
  ui.toasts = [...ui.toasts, { id, text }];
  setTimeout(() => (ui.toasts = ui.toasts.filter((t) => t.id !== id)), 3200);
}

export const fmt = (ms: number) => {
  if (!isFinite(ms) || ms < 0) ms = 0;
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`;
};

export const artistsText = (item: { artists: { name: string }[]; show?: { name: string } | null } | null | undefined) =>
  item ? (item.artists.length ? item.artists.map((a) => a.name).join(', ') : item.show?.name ?? '') : '';
