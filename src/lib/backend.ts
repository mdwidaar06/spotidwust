// Thin wrappers over the Rust commands and events.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { EqSettings, AuthStatus, ListName, PlayerState, QueueItem, QueueSnapshot, Repeat, SecretName, SecretStatus, Settings, SoloistStatus, VizFrame } from './types';

export interface NowPlayingInfo { title: string | null; artist: string | null; album: string | null; cover: string | null; durationMs: number | null; positionMs: number | null; playing: boolean }
export interface AppInfo { version: string; configDir: string; cacheDir: string; cacheBytes: number }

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
  playContext: (items: QueueItem[], start: number, name?: string, uri?: string, positionMs?: number) =>
    invoke<void>('play_context', { items, start, name: name ?? null, uri: uri ?? null, positionMs: positionMs ? Math.round(positionMs) : null }),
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
  // Secrets are write-only from here: the interface learns whether one is set, never its value.
  secretStatus: () => invoke<SecretStatus>('secret_status'),
  setSecret: (name: SecretName, value: string) => invoke<SecretStatus>('set_secret', { name, value }),
  soloistStatus: () => invoke<SoloistStatus>('soloist_status'),
  soloistStart: () => invoke<SoloistStatus>('soloist_start'),
  soloistStop: () => invoke<SoloistStatus>('soloist_stop'),
  mediaUpdate: (now: NowPlayingInfo) => invoke<void>('media_update', { now }),
  appInfo: () => invoke<AppInfo>('app_info'),
  clearCache: (waveforms: boolean) => invoke<number>('clear_cache', { waveforms }),
  quit: () => invoke<void>('quit_app'),
  setEqualizer: (equalizer: EqSettings) => invoke<EqSettings>('set_equalizer', { equalizer }),
};

export const events = {
  playerState: (cb: (s: PlayerState) => void): Promise<UnlistenFn> => listen<PlayerState>('player-state', (e) => cb(e.payload)),
  queue: (cb: (s: QueueSnapshot) => void): Promise<UnlistenFn> => listen<QueueSnapshot>('queue', (e) => cb(e.payload)),
  viz: (cb: (f: VizFrame) => void): Promise<UnlistenFn> => listen<VizFrame>('viz', (e) => cb(e.payload)),
  mediaKey: (cb: (action: string) => void): Promise<UnlistenFn> => listen<string>('media-key', (e) => cb(e.payload)),
  playerError: (cb: (msg: string) => void): Promise<UnlistenFn> => listen<string>('player-error', (e) => cb(e.payload)),
  mediaSeek: (cb: (ms: number) => void): Promise<UnlistenFn> => listen<number>('media-seek', (e) => cb(e.payload)),
  mediaSeekBy: (cb: (ms: number) => void): Promise<UnlistenFn> => listen<number>('media-seek-by', (e) => cb(e.payload)),
  mediaVolume: (cb: (v: number) => void): Promise<UnlistenFn> => listen<number>('media-volume', (e) => cb(e.payload)),
  trayMini: (cb: () => void): Promise<UnlistenFn> => listen('tray-mini', () => cb()),
  soloistLog: (cb: (line: string) => void): Promise<UnlistenFn> => listen<string>('soloist-log', (e) => cb(e.payload)),
};
