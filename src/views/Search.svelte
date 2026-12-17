<script lang="ts">
  import { glide } from '../lib/motion';
  import Card from '../components/Card.svelte';
  import TrackList from '../components/TrackList.svelte';
  import Icon from '../components/Icon.svelte';
  import { ui, toast, fmt } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem, parseSpotifyLink } from '../lib/spotify';
  import { recentSearches, remember, forget, type RecentEntry } from '../lib/history';
  import type { QueueItem } from '../lib/types';

  let { q = '' }: { q?: string } = $props();
  type Tab = 'all' | 'tracks' | 'artists' | 'albums' | 'playlists' | 'shows' | 'episodes';
  const TYPE: Record<Exclude<Tab, 'all'>, string> = { tracks: 'track', artists: 'artist', albums: 'album', playlists: 'playlist', shows: 'show', episodes: 'episode' };
  const LABEL: Record<Tab, string> = { all: 'All', tracks: 'Songs', artists: 'Artists', albums: 'Albums', playlists: 'Playlists', shows: 'Podcasts', episodes: 'Episodes' };

  let results = $state<any>(null);
  let tab = $state<Tab>('all');
  let more = $state<any[]>([]);
  let total = $state(0);
  let loadingMore = $state(false);
  let failed = $state('');
  let recent = $state<RecentEntry[]>(recentSearches());
  let topArtists = $state<any[]>([]);
  let seq = 0;

  // A pasted Spotify link opens straight away.
  $effect(() => {
    const link = parseSpotifyLink(q);
    if (!link) return;
    (async () => {
      try {
        if (link.kind === 'track') {
          const t: any = await spotify.track(link.id);
          ui.go({ name: 'album', id: t.album.id });
          const item = toItem(t);
          if (item) player.playItems([item], 0, t.name);
        } else if (link.kind === 'episode') {
          const e: any = await spotify.episode(link.id);
          ui.go({ name: 'show', id: e.show.id });
        } else ui.go({ name: link.kind, id: link.id } as any);
      } catch (e: any) { toast(e.message); }
    })();
  });

  $effect(() => {
    const query = q.trim();
    const t = tab;
    more = []; failed = '';
    if (!query || parseSpotifyLink(query)) { results = null; return; }
    const mine = ++seq;
    const types = t === 'all' ? 'track,artist,album,playlist,show,episode' : TYPE[t];
    spotify.search(query, types, t === 'all' ? 10 : 50)
      .then((r: any) => {
        if (mine !== seq) return;
        results = r;
        total = t === 'all' ? 0 : r?.[t]?.total ?? 0;
      })
      .catch((e) => { if (mine === seq) { failed = e.message; results = null; } });
    // Remember a search once it has settled for a moment.
    const timer = setTimeout(() => mine === seq && (recent = remember({ kind: 'query', q: query })), 2500);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (!q.trim() && !topArtists.length) spotify.topArtists('short_term', 12).then((r: any) => (topArtists = r.items ?? [])).catch(() => {});
  });

  const list = (key: string) => [...(results?.[key]?.items ?? []), ...(tab === key ? more : [])].filter(Boolean);
  const tracks = $derived<QueueItem[]>(list('tracks').map((t: any) => toItem(t)).filter(Boolean) as QueueItem[]);
  const artists = $derived<any[]>(list('artists'));
  const albums = $derived<any[]>(list('albums'));
  const playlists = $derived<any[]>(list('playlists'));
  const shows = $derived<any[]>(list('shows'));
  const episodes = $derived<any[]>(list('episodes'));
  const best = $derived.by(() => {
    const query = q.trim().toLowerCase();
    const a = artists[0];
    if (a && (a.name.toLowerCase() === query || tracks[0]?.artists[0]?.id === a.id)) return { kind: 'artist' as const, v: a };
    const al = albums[0];
    if (al && al.name.toLowerCase() === query) return { kind: 'album' as const, v: al };
    if (tracks[0]) return { kind: 'track' as const, v: tracks[0] };
    if (a) return { kind: 'artist' as const, v: a };
    return null;
  });
  const canLoadMore = $derived(tab !== 'all' && list(tab).length < Math.min(total, 1000));

  async function loadMore() {
    if (loadingMore || tab === 'all') return;
    loadingMore = true;
    const t = tab;
    try {
      const r: any = await spotify.search(q.trim(), TYPE[t], 50, list(t).length);
      if (t === tab) more = [...more, ...(r?.[t]?.items ?? []).filter(Boolean)];
    } catch (e: any) { toast(e.message); }
    loadingMore = false;
  }

  function open(entry: RecentEntry) {
    recent = remember(entry);
    if (entry.kind === 'query') ui.route = { name: 'search', q: entry.q };
    else ui.go({ name: entry.kind, id: entry.id } as any);
  }
  const openArtist = (a: any) => open({ kind: 'artist', id: a.id, name: a.name, image: img(a.images, 64), sub: 'Artist' });
  const openAlbum = (a: any) => open({ kind: 'album', id: a.id, name: a.name, image: img(a.images, 64), sub: `Album · ${a.artists.map((x: any) => x.name).join(', ')}` });
  const openPlaylist = (p: any) => open({ kind: 'playlist', id: p.id, name: p.name, image: img(p.images, 64), sub: `Playlist · ${p.owner?.display_name ?? ''}` });
  const openShow = (s: any) => open({ kind: 'show', id: s.id, name: s.name, image: img(s.images, 64), sub: `Podcast · ${s.publisher ?? ''}` });

  async function playAlbum(a: any) {
    const items = (await spotify.albumTracks(a.id)).map((t: any) => toItem(t, a)).filter(Boolean) as QueueItem[];
    player.playItems(items, 0, a.name, a.uri);
  }
  function playEpisode(e: any) {
    const item = toItem({ ...e, type: 'episode' });
    if (item) player.playItems([item], 0, e.name);
  }
</script>

{#snippet episodeRow(e: any)}
  <div class="ep" role="button" tabindex="0" ondblclick={() => playEpisode(e)} onkeydown={(ev) => ev.key === 'Enter' && playEpisode(e)}>
    <img src={img(e.images, 64) ?? ''} alt="" loading="lazy" />
    <div class="ep-txt">
      <b class="ellipsis">{e.name}</b>
      <span class="dim ellipsis">{e.release_date ?? ''} · {fmt(e.duration_ms)}</span>
    </div>
    <button class="icon-btn" aria-label="Play {e.name}" onclick={() => playEpisode(e)}><Icon name="play" size={16} fill /></button>
  </div>
{/snippet}

<div class="page-pad">
  {#if !q.trim()}
    {#if recent.length}
      <div class="head"><h2 class="section-title">Recent searches</h2><button class="dim link" onclick={() => (recent = forget(null))}>Clear</button></div>
      <div class="recent">
        {#each recent as r (r.kind === 'query' ? 'q' + r.q : r.kind + r.id)}
          <div class="rc">
            <button class="rc-main" onclick={() => open(r)}>
              {#if r.kind === 'query'}<span class="qicon"><Icon name="search" size={18} /></span><span class="ellipsis">{r.q}</span>
              {:else}<img src={r.image ?? ''} alt="" class:round={r.kind === 'artist'} /><span class="rc-txt"><b class="ellipsis">{r.name}</b><small class="dim ellipsis">{r.sub}</small></span>{/if}
            </button>
            <button class="icon-btn" aria-label="Remove from recent searches" onclick={() => (recent = forget(r))}><Icon name="close" size={14} /></button>
          </div>
        {/each}
      </div>
    {:else}
      <h2 class="section-title">Search</h2>
      <p class="dim">Type in the box above, or paste a Spotify link. Press <span class="kbd">Ctrl K</span> any time to jump there.</p>
    {/if}
    {#if topArtists.length}
      <h2 class="section-title">Your top artists lately</h2>
      <div class="grid">{#each topArtists as a (a.id)}<Card round image={img(a.images)} title={a.name} subtitle="Artist" onopen={() => ui.go({ name: 'artist', id: a.id })} />{/each}</div>
    {/if}
    <h2 class="section-title">Jump back in</h2>
    <div class="grid">{#each ui.playlists.slice(0, 12) as p (p.id)}<Card image={img(p.images)} title={p.name} subtitle="Playlist" onopen={() => ui.go({ name: 'playlist', id: p.id })} />{/each}</div>
  {:else if parseSpotifyLink(q)}
    <p class="dim">Opening link…</p>
  {:else}
    <div class="chips" use:glide>{#each Object.keys(LABEL) as t}<button class="chip" class:on={tab === t} onclick={() => (tab = t as Tab)}>{LABEL[t as Tab]}</button>{/each}</div>
    {#if failed}
      <p class="dim">Search didn't work: {failed}</p>
    {:else if !results}
      <p class="dim">Searching…</p>
    {:else if tab === 'all'}
      {#if !tracks.length && !artists.length && !albums.length && !playlists.length && !shows.length}
        <p class="dim">No results for “{q}”. Check the spelling, or try fewer words.</p>
      {/if}
      <div class="top">
        {#if best}
          <section>
            <h2 class="section-title">Top result</h2>
            {#if best.kind === 'artist'}
              <button class="best glass" onclick={() => openArtist(best.v)}><img class="round" src={img(best.v.images) ?? ''} alt="" /><b>{best.v.name}</b><span class="dim">Artist</span></button>
            {:else if best.kind === 'album'}
              <button class="best glass" onclick={() => openAlbum(best.v)} ondblclick={() => playAlbum(best.v)}><img src={img(best.v.images) ?? ''} alt="" /><b>{best.v.name}</b><span class="dim">Album · {best.v.artists.map((a: any) => a.name).join(', ')}</span></button>
            {:else}
              <button class="best glass" ondblclick={() => player.playItems(tracks, 0, `Search: ${q}`)} onclick={() => best.v.album && ui.go({ name: 'album', id: best.v.album.id })}><img src={best.v.image ?? ''} alt="" /><b>{best.v.name}</b><span class="dim">Song · {best.v.artists.map((a: any) => a.name).join(', ')}</span></button>
            {/if}
          </section>
        {/if}
        {#if tracks.length}
          <section class="songs">
            <h2 class="section-title">Songs</h2>
            <TrackList tracks={tracks.slice(0, 4)} contextName={`Search: ${q}`} showAlbum={false} numbered={false} />
          </section>
        {/if}
      </div>
      {#if artists.length}<h2 class="section-title">Artists</h2><div class="grid">{#each artists.slice(0, 6) as a (a.id)}<Card round image={img(a.images)} title={a.name} subtitle="Artist" onopen={() => openArtist(a)} />{/each}</div>{/if}
      {#if albums.length}<h2 class="section-title">Albums</h2><div class="grid">{#each albums.slice(0, 6) as a (a.id)}<Card image={img(a.images)} title={a.name} subtitle={`${a.release_date?.slice(0, 4) ?? ''} · ${a.artists.map((x: any) => x.name).join(', ')}`} onopen={() => openAlbum(a)} onplay={() => playAlbum(a)} />{/each}</div>{/if}
      {#if playlists.length}<h2 class="section-title">Playlists</h2><div class="grid">{#each playlists.slice(0, 6) as p (p.id)}<Card image={img(p.images)} title={p.name} subtitle={`By ${p.owner?.display_name ?? ''}`} onopen={() => openPlaylist(p)} />{/each}</div>{/if}
      {#if shows.length}<h2 class="section-title">Podcasts</h2><div class="grid">{#each shows.slice(0, 6) as s (s.id)}<Card image={img(s.images)} title={s.name} subtitle={s.publisher} onopen={() => openShow(s)} />{/each}</div>{/if}
      {#if episodes.length}<h2 class="section-title">Episodes</h2><div class="eps">{#each episodes.slice(0, 4) as e (e.id)}{@render episodeRow(e)}{/each}</div>{/if}
    {:else}
      {#if !list(tab).length}<p class="dim">No {LABEL[tab].toLowerCase()} found for “{q}”.</p>{/if}
      {#if tab === 'tracks'}
        <TrackList tracks={tracks} contextName={`Search: ${q}`} />
      {:else if tab === 'episodes'}
        <div class="eps">{#each episodes as e (e.id)}{@render episodeRow(e)}{/each}</div>
      {:else}
        <div class="grid">
          {#if tab === 'artists'}{#each artists as a (a.id)}<Card round image={img(a.images)} title={a.name} subtitle="Artist" onopen={() => openArtist(a)} />{/each}
          {:else if tab === 'albums'}{#each albums as a (a.id)}<Card image={img(a.images)} title={a.name} subtitle={`${a.release_date?.slice(0, 4) ?? ''} · ${a.artists.map((x: any) => x.name).join(', ')}`} onopen={() => openAlbum(a)} onplay={() => playAlbum(a)} />{/each}
          {:else if tab === 'playlists'}{#each playlists as p (p.id)}<Card image={img(p.images)} title={p.name} subtitle={`By ${p.owner?.display_name ?? ''}`} onopen={() => openPlaylist(p)} />{/each}
          {:else}{#each shows as s (s.id)}<Card image={img(s.images)} title={s.name} subtitle={s.publisher} onopen={() => openShow(s)} />{/each}{/if}
        </div>
      {/if}
      {#if canLoadMore}<div class="more"><button class="pill" disabled={loadingMore} onclick={loadMore}>{loadingMore ? 'Loading…' : 'Show more'}</button></div>{/if}
    {/if}
  {/if}
</div>

<style>
  .chips { display: inline-flex; flex-wrap: wrap; gap: 2px; margin-bottom: 4px; align-self: flex-start; }
  .head { display: flex; align-items: baseline; justify-content: space-between; }
  .link { font-size: 13px; font-weight: 600; }
  .link:hover { color: var(--text); }
  .recent { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 6px; }
  .rc { display: flex; align-items: center; border-radius: var(--radius-sm); }
  .rc:hover { background: var(--surface-hover); }
  .rc-main { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; padding: 8px; text-align: left; }
  .rc img, .qicon { width: 44px; height: 44px; border-radius: 6px; object-fit: cover; flex: none; background: var(--surface-active); display: grid; place-items: center; color: var(--text-dim); }
  .rc img.round { border-radius: 50%; }
  .rc-txt { display: flex; flex-direction: column; min-width: 0; }
  .top { display: grid; grid-template-columns: minmax(280px, 2fr) 3fr; gap: 24px; }
  .best { display: flex; flex-direction: column; align-items: flex-start; gap: 10px; padding: 20px; width: 100%; text-align: left; transition: background .2s; }
  .best:hover { background: var(--surface-hover); }
  .best img { width: 96px; height: 96px; border-radius: 8px; object-fit: cover; box-shadow: var(--shadow); }
  .best img.round { border-radius: 50%; }
  .best b { font-size: 30px; font-family: var(--font-display); }
  .eps { display: flex; flex-direction: column; gap: 4px; }
  .ep { display: flex; align-items: center; gap: 14px; padding: 8px; border-radius: var(--radius-sm); cursor: default; }
  .ep:hover { background: var(--surface-hover); }
  .ep img { width: 56px; height: 56px; border-radius: 8px; object-fit: cover; flex: none; }
  .ep-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; font-size: 13px; }
  .ep-txt b { font-size: 15px; }
  .more { display: flex; justify-content: center; margin: 24px 0; }
  @media (max-width: 1000px) { .top { grid-template-columns: 1fr; } }
</style>
