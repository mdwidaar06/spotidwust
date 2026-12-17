import { beforeEach, describe, expect, it } from 'vitest';
import { forget, recentSearches, remember } from './history';
import { parseSpotifyLink } from './spotify';

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  (globalThis as any).localStorage = {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => store.set(k, v),
  };
});

describe('recent searches', () => {
  it('keeps the newest first without duplicates', () => {
    remember({ kind: 'query', q: 'radiohead' });
    remember({ kind: 'artist', id: 'a1', name: 'Björk', image: null, sub: 'Artist' });
    remember({ kind: 'query', q: 'Radiohead' });
    const list = recentSearches();
    expect(list.length).toBe(2);
    expect(list[0]).toEqual({ kind: 'query', q: 'Radiohead' });
  });
  it('ignores empty queries and caps the list', () => {
    remember({ kind: 'query', q: '   ' });
    expect(recentSearches()).toEqual([]);
    for (let i = 0; i < 20; i++) remember({ kind: 'query', q: `q${i}` });
    expect(recentSearches().length).toBe(12);
  });
  it('forgets one or all', () => {
    remember({ kind: 'query', q: 'a' });
    remember({ kind: 'query', q: 'b' });
    expect(forget({ kind: 'query', q: 'a' }).length).toBe(1);
    expect(forget(null)).toEqual([]);
  });
});

describe('spotify links', () => {
  it('reads open.spotify.com links and URIs', () => {
    expect(parseSpotifyLink('https://open.spotify.com/album/4LH4d3cOWNNsVw41Gqt2kv?si=abc')).toEqual({ kind: 'album', id: '4LH4d3cOWNNsVw41Gqt2kv' });
    expect(parseSpotifyLink('https://open.spotify.com/intl-de/track/11dFghVXANMlKmJXsNCbNl')).toEqual({ kind: 'track', id: '11dFghVXANMlKmJXsNCbNl' });
    expect(parseSpotifyLink('spotify:artist:0OdUWJ0sBjDrqHygGUXeCF')).toEqual({ kind: 'artist', id: '0OdUWJ0sBjDrqHygGUXeCF' });
    expect(parseSpotifyLink('just words')).toBeNull();
  });
});
