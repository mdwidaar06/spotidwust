<script lang="ts">
  import Card from '../components/Card.svelte';
  import { ui } from '../lib/ui.svelte';
  import { spotify, img } from '../lib/spotify';

  let tab = $state<'playlists' | 'albums' | 'artists' | 'podcasts'>('playlists');
  let albums = $state<any[]>([]);
  let artists = $state<any[]>([]);
  let shows = $state<any[]>([]);
  $effect(() => {
    if (tab === 'albums' && !albums.length) spotify.savedAlbums().then((a) => (albums = a.map((x: any) => x.album))).catch(() => {});
    if (tab === 'artists' && !artists.length) spotify.followedArtists().then((a) => (artists = a)).catch(() => {});
    if (tab === 'podcasts' && !shows.length) spotify.savedShows().then((a) => (shows = a.map((x: any) => x.show))).catch(() => {});
  });
</script>

<div class="page-pad">
  <h2 class="section-title">Your Library</h2>
  <div class="chips">{#each ['playlists', 'albums', 'artists', 'podcasts'] as t}<button class="chip" class:on={tab === t} onclick={() => (tab = t as typeof tab)}>{t[0].toUpperCase() + t.slice(1)}</button>{/each}</div>
  <div class="grid">
    {#if tab === 'playlists'}
      <Card image={null} title="Liked Songs" subtitle="Your saved songs" onopen={() => ui.go({ name: 'liked' })} />
      {#each ui.playlists as p (p.id)}<Card image={img(p.images)} title={p.name} subtitle={`By ${p.owner?.display_name ?? ''}`} onopen={() => ui.go({ name: 'playlist', id: p.id })} />{/each}
    {:else if tab === 'albums'}
      {#each albums as a (a.id)}<Card image={img(a.images)} title={a.name} subtitle={a.artists.map((x: any) => x.name).join(', ')} onopen={() => ui.go({ name: 'album', id: a.id })} />{/each}
    {:else if tab === 'artists'}
      {#each artists as a (a.id)}<Card round image={img(a.images)} title={a.name} subtitle="Artist" onopen={() => ui.go({ name: 'artist', id: a.id })} />{/each}
    {:else}
      {#each shows as s (s.id)}<Card image={img(s.images)} title={s.name} subtitle={s.publisher} onopen={() => {}} />{/each}
    {/if}
  </div>
  {#if tab === 'podcasts'}<p class="dim note">Podcast playback is coming in a later version; your saved shows are listed here.</p>{/if}
</div>

<style>.chips { display: flex; gap: 8px; margin-bottom: 18px; } .note { margin-top: 18px; font-size: 13px; }</style>
