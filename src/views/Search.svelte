<script lang="ts">
  import Card from '../components/Card.svelte';
  import TrackList from '../components/TrackList.svelte';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem } from '../lib/spotify';
  import type { QueueItem } from '../lib/types';

  let { q = '' }: { q?: string } = $props();
  let results = $state<any>(null);
  let tab = $state<'all' | 'tracks' | 'artists' | 'albums' | 'playlists'>('all');
  let seq = 0;

  $effect(() => {
    const query = q.trim();
    if (!query) { results = null; return; }
    const mine = ++seq;
    spotify.search(query, 'track,artist,album,playlist', tab === 'all' ? 20 : 50).then((r) => mine === seq && (results = r)).catch((e) => toast(e.message));
  });

  const tracks = $derived<QueueItem[]>((results?.tracks?.items ?? []).map((t: any) => toItem(t)).filter(Boolean));
  const artists = $derived<any[]>((results?.artists?.items ?? []).filter(Boolean));
  const albums = $derived<any[]>((results?.albums?.items ?? []).filter(Boolean));
  const playlists = $derived<any[]>((results?.playlists?.items ?? []).filter(Boolean));
  const best = $derived(artists[0] && tracks[0]?.artists[0]?.id === artists[0].id ? { kind: 'artist', v: artists[0] } : tracks[0] ? { kind: 'track', v: tracks[0] } : null);
</script>

<div class="page-pad">
  {#if !q.trim()}
    <h2 class="section-title">Search</h2>
    <p class="dim">Type in the search box above. Press <span class="kbd">Ctrl K</span> any time to jump there.</p>
    <h2 class="section-title">Jump back in</h2>
    <div class="grid">{#each ui.playlists.slice(0, 12) as p (p.id)}<Card image={img(p.images)} title={p.name} subtitle="Playlist" onopen={() => ui.go({ name: 'playlist', id: p.id })} />{/each}</div>
  {:else if results}
    <div class="chips">{#each ['all', 'tracks', 'artists', 'albums', 'playlists'] as t}<button class="chip" class:on={tab === t} onclick={() => (tab = t as typeof tab)}>{t === 'all' ? 'All' : t[0].toUpperCase() + t.slice(1)}</button>{/each}</div>

    {#if tab === 'all'}
      <div class="top">
        {#if best}
          <section>
            <h2 class="section-title">Top result</h2>
            {#if best.kind === 'artist'}
              <button class="best glass" onclick={() => ui.go({ name: 'artist', id: best.v.id })}><img class="round" src={img(best.v.images) ?? ''} alt="" /><b>{best.v.name}</b><span class="dim">Artist</span></button>
            {:else}
              <button class="best glass" ondblclick={() => player.playItems(tracks, 0, `Search: ${q}`)} onclick={() => best.v.album && ui.go({ name: 'album', id: best.v.album.id })}><img src={best.v.image ?? ''} alt="" /><b>{best.v.name}</b><span class="dim">Song · {best.v.artists.map((a: any) => a.name).join(', ')}</span></button>
            {/if}
          </section>
        {/if}
        <section class="songs">
          <h2 class="section-title">Songs</h2>
          <TrackList tracks={tracks.slice(0, 4)} contextName={`Search: ${q}`} showAlbum={false} />
        </section>
      </div>
      {#if artists.length}<h2 class="section-title">Artists</h2><div class="grid">{#each artists.slice(0, 6) as a (a.id)}<Card round image={img(a.images)} title={a.name} subtitle="Artist" onopen={() => ui.go({ name: 'artist', id: a.id })} />{/each}</div>{/if}
      {#if albums.length}<h2 class="section-title">Albums</h2><div class="grid">{#each albums.slice(0, 6) as a (a.id)}<Card image={img(a.images)} title={a.name} subtitle={a.artists.map((x: any) => x.name).join(', ')} onopen={() => ui.go({ name: 'album', id: a.id })} />{/each}</div>{/if}
      {#if playlists.length}<h2 class="section-title">Playlists</h2><div class="grid">{#each playlists.slice(0, 6) as p (p.id)}<Card image={img(p.images)} title={p.name} subtitle={`By ${p.owner?.display_name ?? ''}`} onopen={() => ui.go({ name: 'playlist', id: p.id })} />{/each}</div>{/if}
    {:else if tab === 'tracks'}
      <TrackList tracks={tracks} contextName={`Search: ${q}`} />
    {:else if tab === 'artists'}
      <div class="grid">{#each artists as a (a.id)}<Card round image={img(a.images)} title={a.name} subtitle="Artist" onopen={() => ui.go({ name: 'artist', id: a.id })} />{/each}</div>
    {:else if tab === 'albums'}
      <div class="grid">{#each albums as a (a.id)}<Card image={img(a.images)} title={a.name} subtitle={a.artists.map((x: any) => x.name).join(', ')} onopen={() => ui.go({ name: 'album', id: a.id })} />{/each}</div>
    {:else}
      <div class="grid">{#each playlists as p (p.id)}<Card image={img(p.images)} title={p.name} subtitle={`By ${p.owner?.display_name ?? ''}`} onopen={() => ui.go({ name: 'playlist', id: p.id })} />{/each}</div>
    {/if}
  {:else}
    <p class="dim">Searching…</p>
  {/if}
</div>

<style>
  .chips { display: flex; gap: 8px; margin-bottom: 4px; }
  .top { display: grid; grid-template-columns: minmax(280px, 2fr) 3fr; gap: 24px; }
  .best { display: flex; flex-direction: column; align-items: flex-start; gap: 10px; padding: 20px; width: 100%; text-align: left; transition: background .2s; }
  .best:hover { background: var(--surface-hover); }
  .best img { width: 96px; height: 96px; border-radius: 8px; object-fit: cover; box-shadow: var(--shadow); }
  .best img.round { border-radius: 50%; }
  .best b { font-size: 30px; font-family: var(--font-display); }
  @media (max-width: 1000px) { .top { grid-template-columns: 1fr; } }
</style>
