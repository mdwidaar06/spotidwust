// The one source of truth for what is playing, whether on this computer
// (the built-in librespot player, full queue editing) or on another Spotify
// Connect device (controlled through the Web API).
import { backend, events } from './backend';
import { spotify, toItem, idOf, kindOf } from './spotify';
import { sendNotification, isPermissionGranted, requestPermission } from '@tauri-apps/plugin-notification';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { PlayerState, QueueItem, QueueSnapshot, Repeat, VizFrame, ListName } from './types';
import { toast, ui, artistsText } from './ui.svelte';

export type Device = { id: string; name: string; type: string; volume: number | null; local: boolean; soloist?: boolean };

/** Pause at a time (ms since epoch) or when the current song ends. */
export type SleepTimer = { until: number } | { endOfTrack: true } | null;

const emptySnapshot: QueueSnapshot = { current: null, queue: [], upcoming: [], history: [], contextName: null, contextUri: null, shuffle: false, repeat: 'off' };

class Player {
  state = $state<PlayerState>({ ready: false, playing: false, positionMs: 0, item: null, volume: 0.8, shuffle: false, repeat: 'off', bitrate: 320 });
  queue = $state<QueueSnapshot>(emptySnapshot);
  /** Interpolated position, updated every animation frame. */
  positionMs = $state(0);
  viz = $state.raw<VizFrame | null>(null);
  /** Peaks 0..1 per 100 ms for the current track (grows as it plays). */
  waveform = $state.raw<number[]>([]);
  liked = $state(false);
  /** null = this computer. */
  remote = $state<Device | null>(null);
  devices = $state<Device[]>([]);
  muted = $state(false);
  sleep = $state<SleepTimer>(null);
  /** Shown while Spotidwid waits for Soloist to appear as a device. */
  soloistStarting = $state(false);
  private beforeMute = 0.8;
  private lastMedia = '';
  private anchor = { pos: 0, at: performance.now(), playing: false };
  private pollTimer: number | undefined;

  get item(): QueueItem | null { return this.state.item; }
  get playing() { return this.state.playing; }
  get durationMs() { return this.state.item?.durationMs ?? 0; }
  get isLocal() { return this.remote === null; }

  async init() {
    await events.playerState((s) => this.apply(s));
    await events.queue((q) => (this.queue = q));
    await events.viz((f) => this.onViz(f));
    await events.playerError((m) => toast(m));
    await events.mediaKey((a) => {
      if (a === 'toggle') this.toggle();
      else if (a === 'play') this.play();
      else if (a === 'next') this.next();
      else if (a === 'previous') this.previous();
      else if (a === 'pause') this.pause();
      else if (a === 'forward') this.seekBy(10000);
      else if (a === 'back') this.seekBy(-10000);
    });
    await events.mediaSeek((ms) => this.seek(ms));
    await events.mediaSeekBy((ms) => this.seekBy(ms));
    await events.mediaVolume((v) => this.setVolume(v));
    // The clock: 4 updates a second while playing (smooth enough for the time,
    // progress bar and lyrics), 1 a second when paused. Not every frame: every
    // update re-renders whatever shows the position.
    const tick = () => {
      const a = this.anchor;
      const p = a.playing ? a.pos + (performance.now() - a.at) : a.pos;
      this.positionMs = Math.round(Math.min(p, this.durationMs || p));
      const sleep = this.sleep;
      if (sleep && 'until' in sleep && Date.now() >= sleep.until) {
        this.sleep = null;
        if (this.state.playing) { this.pause(); toast('Sleep timer: paused'); }
      }
      setTimeout(tick, document.hidden ? 2000 : a.playing ? 250 : 1000);
    };
    tick();
    this.pollTimer = window.setInterval(() => this.remote && this.pollRemote(), 3000);
  }

  async startEngine() {
    const s = await backend.engineStart();
    this.apply(s);
    this.queue = await backend.queueGet();
  }

  private apply(s: PlayerState) {
    if (!s) return;
    const previousTrack = this.state.item?.uri;
    this.state = s;
    this.anchor = { pos: s.positionMs, at: performance.now(), playing: s.playing };
    this.positionMs = s.positionMs;
    if (s.item?.uri !== previousTrack) this.trackChanged(previousTrack);
    this.publish();
  }

  /** Tells the OS media overlay (and the tray tooltip) what's playing. */
  private publish() {
    const i = this.state.item;
    const now = {
      title: i?.name ?? null,
      artist: i ? artistsText(i) : null,
      album: i?.album?.name ?? i?.show?.name ?? null,
      cover: i?.image ?? null,
      durationMs: i?.durationMs ?? null,
      positionMs: Math.round(this.anchor.pos),
      playing: this.state.playing,
    };
    const key = JSON.stringify({ ...now, positionMs: Math.round(now.positionMs / 2000) });
    if (key === this.lastMedia) return;
    this.lastMedia = key;
    backend.mediaUpdate(now).catch(() => {});
  }

  private async trackChanged(previous?: string) {
    const item = this.state.item;
    this.waveform = [];
    if (!item) { document.title = 'Spotidwid'; return; }
    if (previous && this.sleep && 'endOfTrack' in this.sleep) {
      this.sleep = null;
      this.pause();
      toast('Sleep timer: paused at the end of the song');
    }
    document.title = `${item.name} · ${artistsText(item)}`;
    this.notify(item);
    const id = idOf(item.uri);
    if (this.isLocal) { try { this.waveform = await backend.waveform(id); } catch {} }
    try {
      this.liked = (kindOf(item.uri) === 'episode' ? await spotify.containsEpisodes([id]) : await spotify.containsTracks([id]))[0] ?? false;
    } catch { this.liked = false; }
  }

  /** A desktop notification for a new song, only while Spotidwid is in the background. */
  private async notify(item: QueueItem) {
    if (!ui.settings?.notifications) return;
    try {
      const win = getCurrentWindow();
      if ((await win.isVisible()) && (await win.isFocused())) return;
      let ok = await isPermissionGranted();
      if (!ok) ok = (await requestPermission()) === 'granted';
      if (ok) sendNotification({ title: item.name, body: artistsText(item) });
    } catch {}
  }

  setSleep(timer: SleepTimer) {
    this.sleep = timer;
    if (!timer) toast('Sleep timer off');
    else if ('endOfTrack' in timer) toast('Pausing at the end of this song');
    else toast(`Pausing in ${Math.round((timer.until - Date.now()) / 60000)} minutes`);
  }

  private onViz(f: VizFrame) {
    this.viz = f;
    if (!this.state.item || idOf(this.state.item.uri) !== f.track || !f.buckets.length) return;
    const wave = this.waveform.slice();
    for (let i = 0; i < f.buckets.length; i++) {
      const at = f.bucketStart + i;
      wave[at] = Math.max(wave[at] ?? 0, f.buckets[i]);
    }
    for (let i = 0; i < wave.length; i++) if (wave[i] === undefined) wave[i] = 0;
    this.waveform = wave;
  }

  // --- Controls: built-in player or the remote device ----------------------
  private async guard(fn: () => Promise<unknown>) {
    try { await fn(); } catch (e: any) { toast(String(e?.message ?? e)); }
  }

  /** `positionMs` starts the first item part-way in (podcast resume points). */
  async playItems(items: QueueItem[], start = 0, contextName?: string, contextUri?: string, positionMs?: number) {
    if (!items.length) return;
    if (this.remote) {
      const uris = items.map((i) => i.uri);
      const body: any = contextUri && !contextUri.includes(':collection') ? { context_uri: contextUri, offset: { uri: uris[start] } } : { uris: uris.slice(start, start + 500) };
      if (positionMs) body.position_ms = Math.round(positionMs);
      return this.guard(async () => { await spotify.remotePlay(this.remote!.id, body); setTimeout(() => this.pollRemote(), 600); });
    }
    return this.guard(() => backend.playContext(items, start, contextName, contextUri, positionMs));
  }

  toggle() { return this.remote ? (this.state.playing ? this.pause() : this.play()) : this.guard(() => backend.transport('toggle')); }
  play() { return this.remote ? this.guard(() => spotify.remotePlay(this.remote!.id).then(() => this.optimistic({ playing: true }))) : this.guard(() => backend.transport('play')); }
  pause() { return this.remote ? this.guard(() => spotify.remotePause().then(() => this.optimistic({ playing: false }))) : this.guard(() => backend.transport('pause')); }
  next() { return this.remote ? this.guard(() => spotify.remoteNext().then(() => setTimeout(() => this.pollRemote(), 500))) : this.guard(() => backend.transport('next')); }
  previous() { return this.remote ? this.guard(() => spotify.remotePrevious().then(() => setTimeout(() => this.pollRemote(), 500))) : this.guard(() => backend.transport('previous')); }
  seek(ms: number) {
    this.anchor = { pos: ms, at: performance.now(), playing: this.state.playing };
    this.positionMs = ms;
    return this.remote ? this.guard(() => spotify.remoteSeek(ms)) : this.guard(() => backend.transport('seek', ms));
  }
  seekBy(deltaMs: number) { return this.seek(Math.max(0, Math.min(this.durationMs, this.positionMs + deltaMs))); }
  setVolume(v: number) {
    v = Math.max(0, Math.min(1, v));
    this.state.volume = v;
    this.muted = v === 0;
    return this.remote ? this.guard(() => spotify.remoteVolume(v * 100)) : this.guard(() => backend.transport('volume', v));
  }
  toggleMute() {
    if (this.state.volume > 0) { this.beforeMute = this.state.volume; this.setVolume(0); }
    else this.setVolume(this.beforeMute || 0.8);
  }
  setShuffle(on: boolean) { return this.remote ? this.guard(() => spotify.remoteShuffle(on).then(() => this.optimistic({ shuffle: on }))) : this.guard(() => backend.transport('shuffle', on ? 1 : 0)); }
  cycleRepeat() {
    const next: Repeat = this.state.repeat === 'off' ? 'context' : this.state.repeat === 'context' ? 'track' : 'off';
    return this.remote ? this.guard(() => spotify.remoteRepeat(next).then(() => this.optimistic({ repeat: next }))) : this.guard(() => backend.setRepeat(next));
  }

  addToQueue(items: QueueItem[], next = false) {
    if (this.remote) return this.guard(async () => { for (const i of items) await spotify.remoteQueueAdd(i.uri); toast(next ? 'Added to queue (other devices can only add to the end)' : 'Added to queue'); });
    return this.guard(async () => { await backend.queueAdd(items, next); toast(next ? 'Playing next' : 'Added to queue'); });
  }
  moveInQueue(fromList: ListName, from: number, toList: ListName, to: number) { return this.guard(() => backend.queueMove(fromList, from, toList, to)); }
  removeFromQueue(list: ListName, index: number) { return this.guard(() => backend.queueRemove(list, index)); }
  clearQueue() { return this.guard(() => backend.queueClear()); }
  jump(list: ListName, index: number) { return this.guard(() => backend.queueJump(list, index)); }

  async toggleLike(item: QueueItem | null = this.item) {
    if (!item) return;
    const id = idOf(item.uri);
    const isCurrent = item.uri === this.item?.uri;
    const episode = kindOf(item.uri) === 'episode';
    const has = (ids: string[]) => (episode ? spotify.containsEpisodes(ids) : spotify.containsTracks(ids));
    const now = isCurrent ? !this.liked : !(await has([id]))[0];
    await this.guard(() => (episode ? (now ? spotify.saveEpisodes([id]) : spotify.removeEpisodes([id])) : now ? spotify.saveTracks([id]) : spotify.removeTracks([id])));
    if (isCurrent) this.liked = now;
    toast(episode ? (now ? 'Saved to Your Episodes' : 'Removed from Your Episodes') : now ? 'Added to Liked Songs' : 'Removed from Liked Songs');
  }

  private optimistic(p: Partial<PlayerState>) {
    this.state = { ...this.state, ...p };
    if (p.playing !== undefined) this.anchor = { pos: this.positionMs, at: performance.now(), playing: p.playing };
    this.publish();
  }

  // --- Spotify Connect ------------------------------------------------------
  async refreshDevices(quiet = false) {
    try {
      const list = await spotify.devices();
      this.devices = list
        .filter((d: any) => !d.is_restricted)
        .map((d: any) => ({ id: d.id, name: d.name, type: d.type, volume: d.volume_percent, local: false, soloist: this.isSoloistName(d.name) }));
    } catch (e: any) { if (!quiet) toast(String(e?.message ?? e)); }
  }

  async useDevice(device: Device | null) {
    if (device === null) {
      if (this.remote) await this.guard(() => spotify.remotePause());
      this.remote = null;
      this.apply(await backend.playerState());
      this.queue = await backend.queueGet();
      return;
    }
    // Hand over what's playing here, if anything.
    const wasLocal = !this.remote;
    const handover = wasLocal && this.state.item ? { uri: this.state.item.uri, pos: this.positionMs } : null;
    if (wasLocal) await backend.transport('pause').catch(() => {});
    this.remote = device;
    await this.guard(async () => {
      await spotify.transfer(device.id, true);
      if (handover) await spotify.remotePlay(device.id, { uris: [handover.uri, ...this.queue.queue.map((q) => q.uri), ...this.queue.upcoming.map((q) => q.uri)].slice(0, 300), position_ms: Math.round(handover.pos) });
    });
    setTimeout(() => this.pollRemote(), 800);
  }

  private isSoloistName(name: string) {
    return !!ui.settings && ui.settings.engine === 'soloist' && name === (ui.settings.soloist_device_name.trim() || 'Spotidwid');
  }

  /** Starts Spotify Soloist and switches playback to it once it shows up as a
   *  Spotify Connect device (it can take a few seconds to register). */
  async useSoloist(): Promise<boolean> {
    if (this.soloistStarting) return false;
    this.soloistStarting = true;
    try {
      await backend.soloistStart();
      for (let i = 0; i < 20; i++) {
        await this.refreshDevices(true);
        const d = this.devices.find((x) => x.soloist);
        if (d) { await this.useDevice(d); return true; }
        await new Promise((r) => setTimeout(r, 1500));
      }
      toast('Soloist is running but hasn\'t appeared as a device yet. If this is its first run, open Spotify on your phone, tap the devices button and pick it once to pair it.');
      return false;
    } catch (e: any) {
      toast(String(e?.message ?? e));
      return false;
    } finally {
      this.soloistStarting = false;
    }
  }

  async pollRemote() {
    if (!this.remote) return;
    try {
      const p: any = await spotify.playback();
      if (!p || !p.device) return;
      if (p.device.id !== this.remote.id) this.remote = { id: p.device.id, name: p.device.name, type: p.device.type, volume: p.device.volume_percent, local: false };
      const item = p.item ? toItem(p.item) : null;
      if (this.remote) this.remote.soloist = this.isSoloistName(p.device.name);
      this.apply({ ready: true, playing: p.is_playing, positionMs: p.progress_ms ?? 0, item, volume: (p.device.volume_percent ?? 80) / 100, shuffle: p.shuffle_state, repeat: p.repeat_state as Repeat, bitrate: 0 });
      const q: any = await spotify.remoteQueue().catch(() => null);
      if (q) this.queue = { ...emptySnapshot, current: item, queue: [], upcoming: (q.queue ?? []).map((t: any) => toItem(t)).filter(Boolean), shuffle: p.shuffle_state, repeat: p.repeat_state };
    } catch {}
  }
}

export const player = new Player();
