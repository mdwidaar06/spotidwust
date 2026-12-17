// Spotify Web API client. The Rust core holds the sign-in and hands out a
// fresh access token; every request here goes straight to api.spotify.com.
import { backend } from './backend';
import type { QueueItem } from './types';

const BASE = 'https://api.spotify.com/v1';
let token: string | null = null;
let tokenAt = 0;

async function getToken(force = false): Promise<string> {
  if (!force && token && Date.now() - tokenAt < 50 * 60 * 1000) return token;
  token = await backend.webToken();
  tokenAt = Date.now();
  return token;
}

export class ApiError extends Error {
  constructor(public status: number, message: string) {
    super(message);
  }
}

export async function api<T = any>(path: string, init: RequestInit & { query?: Record<string, string | number | boolean | undefined> } = {}): Promise<T> {
  const url = new URL(path.startsWith('http') ? path : BASE + path);
  for (const [k, v] of Object.entries(init.query ?? {})) if (v !== undefined) url.searchParams.set(k, String(v));
  for (let attempt = 0; attempt < 3; attempt++) {
    const res = await fetch(url, {
      ...init,
      headers: { Authorization: `Bearer ${await getToken(attempt > 0)}`, ...(init.body ? { 'Content-Type': 'application/json' } : {}), ...(init.headers ?? {}) },
    });
    if (res.status === 401 && attempt === 0) continue;
    if (res.status === 429) {
      const wait = Number(res.headers.get('Retry-After') ?? '1');
      await new Promise((r) => setTimeout(r, Math.min(wait, 10) * 1000));
      continue;
    }
    if (res.status === 204 || res.status === 202) return undefined as T;
    const text = await res.text();
    if (!res.ok) {
      let message = res.statusText;
      try { message = JSON.parse(text).error?.message ?? message; } catch {}
      throw new ApiError(res.status, message);
    }
    return (text ? JSON.parse(text) : undefined) as T;
  }
  throw new ApiError(429, 'Spotify is busy, try again in a moment');
}

/** Follows `next` links up to `max` items. */
export async function pages<T>(path: string, query: Record<string, any> = {}, max = 2000, key?: string): Promise<T[]> {
  const out: T[] = [];
  let page: any = await api(path, { query: { limit: 50, ...query } });
  for (;;) {
    const body = key ? page[key] : page;
    out.push(...(body.items ?? []));
    if (!body.next || out.length >= max) break;
    page = await api(body.next);
  }
  return out;
}

export const img = (images?: { url: string; width?: number | null }[] | null, size = 300): string | null => {
  if (!images?.length) return null;
  const sorted = [...images].sort((a, b) => (a.width ?? 0) - (b.width ?? 0));
  return (sorted.find((i) => (i.width ?? 640) >= size) ?? sorted[sorted.length - 1]).url;
};

/**
 * A smaller copy of a Spotify album cover, for thumbnails: decoding a 300 px
 * cover for a 40 px row wastes memory. Other images are returned unchanged.
 */
export function thumb(url: string | null | undefined, px: 64 | 300 | 640 = 64): string | null {
  if (!url) return null;
  const code = px === 64 ? '4851' : px === 300 ? '1e02' : 'b273';
  return url.replace(/(\/image\/ab67616d0000)(4851|1e02|b273)/, `$1${code}`);
}

/** The track (or episode) inside a playlist or library entry. Spotify renamed
 *  `track` to `item` in 2026; accept both. */
export const entryTrack = (x: any) => x?.item ?? x?.track ?? null;

export function toItem(track: any, albumOverride?: any): QueueItem | null {
  if (!track || !track.uri || (track.is_local && !track.id)) return null;
  if (track.type === 'episode' || track.uri.startsWith('spotify:episode:')) {
    const show = albumOverride ?? track.show;
    return {
      uri: track.uri,
      name: track.name,
      artists: [],
      album: null,
      show: show ? { id: show.id, name: show.name } : null,
      image: img(track.images?.length ? track.images : show?.images, 300),
      durationMs: track.duration_ms ?? 0,
      explicit: !!track.explicit,
    };
  }
  const album = albumOverride ?? track.album;
  return {
    uri: track.uri,
    name: track.name,
    artists: (track.artists ?? []).map((a: any) => ({ id: a.id, name: a.name })),
    album: album ? { id: album.id, name: album.name } : null,
    image: img(album?.images, 300),
    durationMs: track.duration_ms ?? 0,
    explicit: !!track.explicit,
  };
}

export const idOf = (uri: string) => uri.split(':').pop() ?? '';
export const kindOf = (uri: string) => uri.split(':')[1] ?? '';
export const openUrlOf = (uri: string) => `https://open.spotify.com/${kindOf(uri)}/${idOf(uri)}`;

/** Turns a pasted open.spotify.com link or spotify: URI into a route-able pair. */
export function parseSpotifyLink(text: string): { kind: string; id: string } | null {
  const t = text.trim();
  let m = t.match(/^spotify:(track|album|artist|playlist|show|episode):([A-Za-z0-9]{22})$/);
  if (m) return { kind: m[1], id: m[2] };
  m = t.match(/open\.spotify\.com\/(?:intl-[a-z-]+\/)?(track|album|artist|playlist|show|episode)\/([A-Za-z0-9]{22})/);
  return m ? { kind: m[1], id: m[2] } : null;
}

// --- Choosing between Spotify's 2026 endpoints and the older ones ----------
// Spotify reshaped its Web API for new developer apps in 2026 (one /me/library
// for saving and following, /items instead of /tracks on playlists, POST
// /me/playlists). Older apps may still be on the previous endpoints, so each
// call tries the new shape first and remembers whichever one works.
const route = new Map<string, 'new' | 'old'>();
const gone = (e: unknown) => e instanceof ApiError && [400, 403, 404, 405, 410, 501].includes(e.status);

async function either<T>(key: string, fresh: () => Promise<T>, old: () => Promise<T>): Promise<T> {
  const known = route.get(key);
  if (known === 'old') return old();
  try {
    const out = await fresh();
    route.set(key, 'new');
    return out;
  } catch (e) {
    if (known === 'new' || !gone(e)) throw e;
    const out = await old();
    route.set(key, 'old');
    return out;
  }
}

const chunk = <T,>(list: T[], size: number) => Array.from({ length: Math.ceil(list.length / size) }, (_, i) => list.slice(i * size, i * size + size));

type Kind = 'track' | 'album' | 'artist' | 'playlist' | 'show' | 'episode';
const OLD_LIBRARY: Record<Kind, string> = { track: '/me/tracks', album: '/me/albums', show: '/me/shows', episode: '/me/episodes', artist: '/me/following', playlist: '' };

/** Saves (or follows) anything: songs, albums, artists, playlists, shows, episodes. */
async function librarySet(kind: Kind, ids: string[], save: boolean) {
  if (!ids.length) return;
  const method = save ? 'PUT' : 'DELETE';
  await either(`library-${kind}`,
    async () => { for (const part of chunk(ids, 40)) await api('/me/library', { method, query: { uris: part.map((id) => `spotify:${kind}:${id}`).join(',') } }); },
    async () => {
      if (kind === 'playlist') { for (const id of ids) await api(`/playlists/${id}/followers`, { method }); return; }
      if (kind === 'artist') { for (const part of chunk(ids, 50)) await api('/me/following', { method, query: { type: 'artist' }, body: JSON.stringify({ ids: part }) }); return; }
      for (const part of chunk(ids, 50)) await api(OLD_LIBRARY[kind], { method, query: { ids: part.join(',') } });
    });
}

async function libraryHas(kind: Kind, ids: string[]): Promise<boolean[]> {
  if (!ids.length) return [];
  return either(`library-has-${kind}`,
    async () => (await Promise.all(chunk(ids, 40).map((part) => api<boolean[]>('/me/library/contains', { query: { uris: part.map((id) => `spotify:${kind}:${id}`).join(',') } })))).flat(),
    async () => {
      if (kind === 'playlist') return Promise.all(ids.map((id) => api<boolean[]>(`/playlists/${id}/followers/contains`).then((r) => r[0]).catch(() => false)));
      if (kind === 'artist') return (await Promise.all(chunk(ids, 50).map((part) => api<boolean[]>('/me/following/contains', { query: { type: 'artist', ids: part.join(',') } })))).flat();
      return (await Promise.all(chunk(ids, 50).map((part) => api<boolean[]>(`${OLD_LIBRARY[kind]}/contains`, { query: { ids: part.join(',') } })))).flat();
    });
}

const playlistItems = (id: string, max = 10000) =>
  either(`playlist-items`, () => pages<any>(`/playlists/${id}/items`, { additional_types: 'track,episode' }, max), () => pages<any>(`/playlists/${id}/tracks`, { additional_types: 'track,episode' }, max));

/** Popular songs. The top-tracks endpoint is closed to many new apps, so fall
 *  back to searching the artist's name and keeping songs that credit them. */
async function artistTop(id: string, name?: string): Promise<any[]> {
  try {
    const r: any = await api(`/artists/${id}/top-tracks`);
    if (r?.tracks?.length) return r.tracks;
  } catch (e) { if (!gone(e)) throw e; }
  if (!name) name = (await api<any>(`/artists/${id}`)).name;
  const r: any = await api('/search', { query: { q: `artist:"${name}"`, type: 'track', limit: 50 } });
  const credited = (r?.tracks?.items ?? []).filter((t: any) => t?.artists?.some((a: any) => a.id === id));
  const seen = new Set<string>();
  return credited
    .sort((a: any, b: any) => (b.popularity ?? 0) - (a.popularity ?? 0))
    .filter((t: any) => { const k = t.name.toLowerCase(); if (seen.has(k)) return false; seen.add(k); return true; })
    .slice(0, 10);
}

// --- Library and catalogue ------------------------------------------------
export const spotify = {
  me: () => api('/me'),
  playlists: () => pages<any>('/me/playlists', {}, 1000),
  playlist: (id: string) => api(`/playlists/${id}`, { query: { additional_types: 'track,episode', fields: undefined } }),
  playlistTracks: playlistItems,
  likedTracks: () => pages<any>('/me/tracks', {}, 10000),
  savedAlbums: () => pages<any>('/me/albums', {}, 2000),
  followedArtists: async () => {
    const out: any[] = [];
    let page: any = await api('/me/following', { query: { type: 'artist', limit: 50 } });
    for (;;) {
      out.push(...page.artists.items);
      if (!page.artists.next) break;
      page = await api(page.artists.next);
    }
    return out;
  },
  savedShows: () => pages<any>('/me/shows', {}, 500),
  savedEpisodes: () => pages<any>('/me/episodes', {}, 500),
  album: (id: string) => api(`/albums/${id}`),
  albumTracks: (id: string) => pages<any>(`/albums/${id}/tracks`, {}, 500),
  artist: (id: string) => api(`/artists/${id}`),
  artistTopTracks: artistTop,
  artistAlbums: (id: string) => pages<any>(`/artists/${id}/albums`, { include_groups: 'album,single,compilation,appears_on' }, 400),
  show: (id: string) => api(`/shows/${id}`),
  showEpisodes: (id: string, max = 500) => pages<any>(`/shows/${id}/episodes`, {}, max),
  episode: (id: string) => api(`/episodes/${id}`),
  track: (id: string) => api(`/tracks/${id}`),
  search: (q: string, types = 'track,artist,album,playlist,show,episode', limit = 20, offset = 0) => api('/search', { query: { q, type: types, limit, offset } }),
  recentlyPlayed: () => api('/me/player/recently-played', { query: { limit: 50 } }),
  topTracks: (range = 'short_term', limit = 30) => api('/me/top/tracks', { query: { limit, time_range: range } }),
  topArtists: (range = 'medium_term', limit = 20) => api('/me/top/artists', { query: { limit, time_range: range } }),
  newReleases: () => api('/browse/new-releases', { query: { limit: 20 } }),

  // Saving and following
  containsTracks: (ids: string[]) => libraryHas('track', ids),
  saveTracks: (ids: string[]) => librarySet('track', ids, true),
  removeTracks: (ids: string[]) => librarySet('track', ids, false),
  containsAlbums: (ids: string[]) => libraryHas('album', ids),
  saveAlbums: (ids: string[]) => librarySet('album', ids, true),
  removeAlbums: (ids: string[]) => librarySet('album', ids, false),
  isFollowing: (ids: string[]) => libraryHas('artist', ids),
  follow: (ids: string[]) => librarySet('artist', ids, true),
  unfollow: (ids: string[]) => librarySet('artist', ids, false),
  followPlaylist: (id: string) => librarySet('playlist', [id], true),
  unfollowPlaylist: (id: string) => librarySet('playlist', [id], false),
  containsShows: (ids: string[]) => libraryHas('show', ids),
  saveShows: (ids: string[]) => librarySet('show', ids, true),
  removeShows: (ids: string[]) => librarySet('show', ids, false),
  containsEpisodes: (ids: string[]) => libraryHas('episode', ids),
  saveEpisodes: (ids: string[]) => librarySet('episode', ids, true),
  removeEpisodes: (ids: string[]) => librarySet('episode', ids, false),

  // Playlist editing
  createPlaylist: (userId: string, name: string, description = '', isPublic = false) => {
    const body = JSON.stringify({ name, description, public: isPublic });
    return either('create-playlist', () => api('/me/playlists', { method: 'POST', body }), () => api(`/users/${userId}/playlists`, { method: 'POST', body }));
  },
  updatePlaylist: (id: string, body: { name?: string; description?: string; public?: boolean; collaborative?: boolean }) =>
    api(`/playlists/${id}`, { method: 'PUT', body: JSON.stringify(body) }),
  /** A JPEG, base64 without the data: prefix, under 256 KB. */
  uploadPlaylistCover: (id: string, jpegBase64: string) =>
    api(`/playlists/${id}/images`, { method: 'PUT', body: jpegBase64, headers: { 'Content-Type': 'image/jpeg' } }),
  addToPlaylist: async (id: string, uris: string[], position?: number) => {
    for (const [i, part] of chunk(uris, 100).entries()) {
      const body = JSON.stringify({ uris: part, position: position === undefined ? undefined : position + i * 100 });
      await either('playlist-add', () => api(`/playlists/${id}/items`, { method: 'POST', body }), () => api(`/playlists/${id}/tracks`, { method: 'POST', body }));
    }
  },
  removeFromPlaylist: (id: string, uris: string[], snapshot?: string) => {
    const fresh = JSON.stringify({ items: uris.map((uri) => ({ uri })), snapshot_id: snapshot });
    const old = JSON.stringify({ tracks: uris.map((uri) => ({ uri })), snapshot_id: snapshot });
    return either('playlist-remove', () => api(`/playlists/${id}/items`, { method: 'DELETE', body: fresh }), () => api(`/playlists/${id}/tracks`, { method: 'DELETE', body: old }));
  },
  reorderPlaylist: (id: string, rangeStart: number, insertBefore: number) => {
    const body = JSON.stringify({ range_start: rangeStart, insert_before: insertBefore, range_length: 1 });
    return either('playlist-reorder', () => api(`/playlists/${id}/items`, { method: 'PUT', body }), () => api(`/playlists/${id}/tracks`, { method: 'PUT', body }));
  },

  // Spotify Connect (other devices)
  devices: () => api('/me/player/devices').then((r: any) => (r?.devices ?? []) as any[]),
  playback: () => api('/me/player', { query: { additional_types: 'track,episode' } }),
  transfer: (deviceId: string, play = true) => api('/me/player', { method: 'PUT', body: JSON.stringify({ device_ids: [deviceId], play }) }),
  remotePlay: (deviceId: string, body?: any) => api('/me/player/play', { method: 'PUT', query: { device_id: deviceId }, body: body ? JSON.stringify(body) : undefined }),
  remotePause: () => api('/me/player/pause', { method: 'PUT' }),
  remoteNext: () => api('/me/player/next', { method: 'POST' }),
  remotePrevious: () => api('/me/player/previous', { method: 'POST' }),
  remoteSeek: (ms: number) => api('/me/player/seek', { method: 'PUT', query: { position_ms: Math.round(ms) } }),
  remoteVolume: (pct: number) => api('/me/player/volume', { method: 'PUT', query: { volume_percent: Math.round(pct) } }),
  remoteShuffle: (on: boolean) => api('/me/player/shuffle', { method: 'PUT', query: { state: on } }),
  remoteRepeat: (state: string) => api('/me/player/repeat', { method: 'PUT', query: { state } }),
  remoteQueueAdd: (uri: string) => api('/me/player/queue', { method: 'POST', query: { uri } }),
  remoteQueue: () => api('/me/player/queue'),
};

/** Total item count of a playlist object, whichever shape Spotify sent. */
export const playlistCount = (p: any): number => p?.items?.total ?? p?.tracks?.total ?? 0;
