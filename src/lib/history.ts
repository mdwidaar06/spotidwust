// Recent searches, kept on this computer only (localStorage).
const KEY = 'spotidwid:recent-searches';
const MAX = 12;

export type RecentEntry =
  | { kind: 'query'; q: string }
  | { kind: 'artist' | 'album' | 'playlist' | 'show'; id: string; name: string; image: string | null; sub: string };

const keyOf = (e: RecentEntry) => (e.kind === 'query' ? `q:${e.q.toLowerCase()}` : `${e.kind}:${e.id}`);

export function recentSearches(): RecentEntry[] {
  try {
    const list = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(list) ? list.slice(0, MAX) : [];
  } catch {
    return [];
  }
}

export function remember(entry: RecentEntry): RecentEntry[] {
  if (entry.kind === 'query' && !entry.q.trim()) return recentSearches();
  const list = [entry, ...recentSearches().filter((e) => keyOf(e) !== keyOf(entry))].slice(0, MAX);
  try { localStorage.setItem(KEY, JSON.stringify(list)); } catch {}
  return list;
}

export function forget(entry: RecentEntry | null): RecentEntry[] {
  const list = entry ? recentSearches().filter((e) => keyOf(e) !== keyOf(entry)) : [];
  try { localStorage.setItem(KEY, JSON.stringify(list)); } catch {}
  return list;
}
