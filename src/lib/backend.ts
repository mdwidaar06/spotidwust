// Thin wrappers over the Rust commands and events.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { AuthStatus, ListName, PlayerState, QueueItem, QueueSnapshot, Repeat, Settings, VizFrame } from './types';

export const backend = {
  authStatus: () => invoke<AuthStatus>('auth_status'),
  getSettings: () => invoke<Settings>('get_settings'),
  saveSettings: (settings: Settings) => invoke<void>('save_settings', { settings }),
  signIn: (kind: 'web' | 'playback') => invoke<void>('sign_in', { kind }),
  signOut: () => invoke<void>('sign_out'),
  webToken: () => invoke<string>('web_token'),
  engineStart: () => invoke<PlayerState>('engine_start'),
  engineRestart: () => invoke<PlayerState>('engine_restart'),
  playerState: () => invoke<PlayerState>('player_state'),
  playContext: (items: QueueItem[], start: number, name?: string, uri?: string) =>
    invoke<void>('play_context', { items, start, name: name ?? null, uri: uri ?? null }),
  queueGet: () => invoke<QueueSnapshot>('queue_get'),
  queueAdd: (items: QueueItem[], next = false) => invoke<void>('queue_add', { items, next }),
  queueMove: (fromList: ListName, from: number, toList: ListName, to: number) =>
    invoke<void>('queue_move', { fromList, from, toList, to }),
  queueRemove: (list: ListName, index: number) => invoke<void>('queue_remove', { list, index }),
  queueClear: () => invoke<void>('queue_clear'),
  queueJump: (list: ListName, index: number) => invoke<void>('queue_jump', { list, index }),
  transport: (action: 'toggle' | 'play' | 'pause' | 'next' | 'previous' | 'seek' | 'volume' | 'shuffle', value?: number) =>
    invoke<void>('transport', { action, value: value ?? null }),
  setRepeat: (repeat: Repeat) => invoke<void>('set_repeat', { repeat }),
  waveform: (trackId: string) => invoke<number[]>('waveform', { trackId }),
  spotifyLyrics: (trackId: string) => invoke<string | null>('spotify_lyrics', { trackId }),
  readSkin: (path: string) => invoke<ArrayBuffer>('read_skin', { path }),
};

export const events = {
  playerState: (cb: (s: PlayerState) => void): Promise<UnlistenFn> => listen<PlayerState>('player-state', (e) => cb(e.payload)),
  queue: (cb: (s: QueueSnapshot) => void): Promise<UnlistenFn> => listen<QueueSnapshot>('queue', (e) => cb(e.payload)),
  viz: (cb: (f: VizFrame) => void): Promise<UnlistenFn> => listen<VizFrame>('viz', (e) => cb(e.payload)),
  mediaKey: (cb: (action: string) => void): Promise<UnlistenFn> => listen<string>('media-key', (e) => cb(e.payload)),
  playerError: (cb: (msg: string) => void): Promise<UnlistenFn> => listen<string>('player-error', (e) => cb(e.payload)),
};
