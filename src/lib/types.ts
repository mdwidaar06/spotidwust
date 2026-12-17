// Shapes shared with the Rust core (src-tauri/src). Keep in step with queue.rs and engine.rs.
export interface Named { id: string; name: string }

export interface QueueItem {
  uid?: number;
  uri: string;
  name: string;
  artists: Named[];
  album?: Named | null;
  /** Set for podcast episodes instead of artists and album. */
  show?: Named | null;
  image?: string | null;
  durationMs: number;
  explicit?: boolean;
}

export type Repeat = 'off' | 'context' | 'track';
export type ListName = 'queue' | 'context';

export interface QueueSnapshot {
  current: QueueItem | null;
  queue: QueueItem[];
  upcoming: QueueItem[];
  history: QueueItem[];
  contextName: string | null;
  contextUri: string | null;
  shuffle: boolean;
  repeat: Repeat;
}

export interface PlayerState {
  ready: boolean;
  playing: boolean;
  positionMs: number;
  item: QueueItem | null;
  volume: number;
  shuffle: boolean;
  repeat: Repeat;
  bitrate: number;
}

/** About 30 times a second while music plays on this computer. */
export interface VizFrame {
  spectrum: number[]; // 64 bands, 0..1, low to high
  scope: number[]; // 256 samples, -1..1
  level: number; // RMS 0..1
  track: string; // track id
  bucketStart: number; // index of buckets[0] in the track waveform
  buckets: number[]; // new waveform peaks (0..1), one per 100 ms
}

export interface Settings {
  client_id: string;
  bitrate: number;
  normalisation: boolean;
  gapless: boolean;
  layout: 'glass' | 'classic';
  appearance: 'dark' | 'light' | 'system';
  accent: string;
  volume: number;
  engine: 'librespot' | 'soloist';
  skin_path: string | null;
  window_effect: 'mica' | 'acrylic' | 'none';
  /** Path to soloist.exe; empty means look next to Spotidwid and on PATH. */
  soloist_path: string;
  soloist_device_name: string;
  close_to_tray: boolean;
  notifications: boolean;
  start_page: 'home' | 'library' | 'liked' | 'last';
  last_route: string | null;
  lyrics_source: 'auto' | 'spotify' | 'lrclib' | 'off';
  equalizer: EqSettings;
  /** Interface preferences (see UiPrefs in theme.ts). */
  ui: Record<string, unknown>;
}

export interface EqSettings {
  enabled: boolean;
  bands: number[];
  preamp: number;
  preset: string;
}

export type SecretName = 'client_secret' | 'soloist_api_key';

export interface SecretStatus {
  client_secret: 'keyring' | 'env' | null;
  soloist_api_key: 'keyring' | 'env' | null;
}

export interface SoloistStatus {
  running: boolean;
  binary: string | null;
  deviceName: string;
  log: string[];
  error: string | null;
}

export interface AuthStatus {
  clientId: string;
  clientIdValid: boolean;
  web: boolean;
  playback: boolean;
  engineReady: boolean;
  redirectUri: string;
}
