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
      headers: { Authorization: `Bearer ${await getToken(attempt > 0)}`, 'Content-Type': 'application/json', ...(init.headers ?? {}) },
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

export function toItem(track: any, albumOverride?: any): QueueItem | null {
  if (!track || !track.uri || track.is_local && !track.id) return null;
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

// --- Library and catalogue ------------------------------------------------
export const spotify = {
  me: () => api('/me'),
  playlists: () => pages<any>('/me/playlists', {}, 1000),
  playlist: (id: string) => api(`/playlists/${id}`, { query: { fields: 'id,name,description,images,owner(id,display_name),followers(total),uri,collaborative,public,tracks(total)' } }),
  playlistTracks: (id: string) => pages<any>(`/playlists/${id}/tracks`, { additional_types: 'track' }, 10000),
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
  album: (id: string) => api(`/albums/${id}`),
  albumTracks: (id: string) => pages<any>(`/albums/${id}/tracks`, {}, 500),
  artist: (id: string) => api(`/artists/${id}`),
  artistTopTracks: (id: string) => api(`/artists/${id}/top-tracks`).then((r: any) => r.tracks),
  artistAlbums: (id: string) => pages<any>(`/artists/${id}/albums`, { include_groups: 'album,single,compilation' }, 200),
  search: (q: string, types = 'track,artist,album,playlist,show', limit = 20) => api('/search', { query: { q, type: types, limit } }),
  recentlyPlayed: () => api('/me/player/recently-played', { query: { limit: 50 } }),
  topTracks: (range = 'short_term') => api('/me/top/tracks', { query: { limit: 30, time_range: range } }),
  topArtists: (range = 'medium_term') => api('/me/top/artists', { query: { limit: 20, time_range: range } }),
  newReleases: () => api('/browse/new-releases', { query: { limit: 20 } }),

  // Saving and following
  containsTracks: (ids: string[]) => ids.length ? api<boolean[]>('/me/tracks/contains', { query: { ids: ids.slice(0, 50).join(',') } }) : Promise.resolve([]),
  saveTracks: (ids: string[]) => api('/me/tracks', { method: 'PUT', body: JSON.stringify({ ids }) }),
  removeTracks: (ids: string[]) => api('/me/tracks', { method: 'DELETE', body: JSON.stringify({ ids }) }),
  containsAlbums: (ids: string[]) => api<boolean[]>('/me/albums/contains', { query: { ids: ids.join(',') } }),
  saveAlbums: (ids: string[]) => api('/me/albums', { method: 'PUT', body: JSON.stringify({ ids }) }),
  removeAlbums: (ids: string[]) => api('/me/albums', { method: 'DELETE', body: JSON.stringify({ ids }) }),
  isFollowing: (ids: string[]) => api<boolean[]>('/me/following/contains', { query: { type: 'artist', ids: ids.join(',') } }),
  follow: (ids: string[]) => api('/me/following', { method: 'PUT', query: { type: 'artist' }, body: JSON.stringify({ ids }) }),
  unfollow: (ids: string[]) => api('/me/following', { method: 'DELETE', query: { type: 'artist' }, body: JSON.stringify({ ids }) }),
  followPlaylist: (id: string) => api(`/playlists/${id}/followers`, { method: 'PUT' }),
  unfollowPlaylist: (id: string) => api(`/playlists/${id}/followers`, { method: 'DELETE' }),

  // Playlist editing
  createPlaylist: (userId: string, name: string, description = '', isPublic = false) =>
    api(`/users/${userId}/playlists`, { method: 'POST', body: JSON.stringify({ name, description, public: isPublic }) }),
  updatePlaylist: (id: string, body: { name?: string; description?: string; public?: boolean }) =>
    api(`/playlists/${id}`, { method: 'PUT', body: JSON.stringify(body) }),
  addToPlaylist: (id: string, uris: string[], position?: number) =>
    api(`/playlists/${id}/tracks`, { method: 'POST', body: JSON.stringify({ uris, position }) }),
  removeFromPlaylist: (id: string, uris: string[], snapshot?: string) =>
    api(`/playlists/${id}/tracks`, { method: 'DELETE', body: JSON.stringify({ tracks: uris.map((uri) => ({ uri })), snapshot_id: snapshot }) }),
  reorderPlaylist: (id: string, rangeStart: number, insertBefore: number) =>
    api(`/playlists/${id}/tracks`, { method: 'PUT', body: JSON.stringify({ range_start: rangeStart, insert_before: insertBefore, range_length: 1 }) }),

  // Spotify Connect (other devices)
  devices: () => api('/me/player/devices').then((r: any) => r.devices as any[]),
  playback: () => api('/me/player'),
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
