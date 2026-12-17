<script lang="ts">
  import Card from '../components/Card.svelte';
  import Icon from '../components/Icon.svelte';
  import { ui } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem, entryTrack } from '../lib/spotify';

  let recent = $state<any[]>([]);
  let top = $state<any[]>([]);
  let artists = $state<any[]>([]);
  let releases = $state<any[]>([]);

  $effect(() => {
    spotify.recentlyPlayed().then((r: any) => {
      const seen = new Set<string>();
      recent = r.items.map((x: any) => x.track).filter((t: any) => t && !seen.has(t.id) && seen.add(t.id)).slice(0, 12);
    }).catch(() => {});
    spotify.topTracks().then((r: any) => (top = r.items)).catch(() => {});
    spotify.topArtists().then((r: any) => (artists = r.items)).catch(() => {});
    spotify.newReleases().then((r: any) => (releases = r.albums.items)).catch(() => {});
  });

  const hour = new Date().getHours();
  const greeting = hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening';
  const quick = $derived(ui.playlists.slice(0, 6));

  async function playPlaylist(p: any) {
    const tracks = (await spotify.playlistTracks(p.id)).map((x: any) => toItem(entryTrack(x))).filter(Boolean) as any[];
    player.playItems(tracks, 0, p.name, p.uri);
  }
  async function playAlbum(a: any) {
    const full = await spotify.album(a.id);
    const tracks = (await spotify.albumTracks(a.id)).map((t: any) => toItem(t, full)).filter(Boolean) as any[];
    player.playItems(tracks, 0, full.name, full.uri);
  }
</script>

<div class="page-pad">
  <h1 class="greet">{greeting}{ui.me?.display_name ? `, ${ui.me.display_name.split(' ')[0]}` : ''}</h1>
  <div class="quick">
    <button class="q" onclick={() => ui.go({ name: 'liked' })}><span class="liked">♥</span><b>Liked Songs</b></button>
    <button class="q" onclick={() => ui.go({ name: 'top' })}><span class="liked alt"><Icon name="chart" size={24} /></span><b>Your top music</b></button>
    <button class="q" onclick={() => ui.go({ name: 'episodes' })}><span class="liked pod"><Icon name="podcast" size={24} /></span><b>Your Episodes</b></button>
    {#each quick as p (p.id)}
      <button class="q" onclick={() => ui.go({ name: 'playlist', id: p.id })} ondblclick={() => playPlaylist(p)}><img src={img(p.images, 64) ?? ''} alt="" /><b class="ellipsis">{p.name}</b></button>
    {/each}
  </div>

  {#if recent.length}
    <h2 class="section-title">Recently played</h2>
    <div class="grid">
      {#each recent as t (t.id)}
        <Card image={img(t.album.images)} title={t.name} subtitle={t.artists.map((a: any) => a.name).join(', ')} onopen={() => ui.go({ name: 'album', id: t.album.id })} onplay={() => player.playItems(recent.map((x) => toItem(x)!), recent.indexOf(t), 'Recently played')} />
      {/each}
    </div>
  {/if}

  {#if top.length}
    <h2 class="section-title">On repeat lately</h2>
    <div class="grid">
      {#each top.slice(0, 12) as t (t.id)}
        <Card image={img(t.album.images)} title={t.name} subtitle={t.artists.map((a: any) => a.name).join(', ')} onopen={() => ui.go({ name: 'album', id: t.album.id })} onplay={() => player.playItems(top.map((x) => toItem(x)!), top.indexOf(t), 'Your top songs')} />
      {/each}
    </div>
  {/if}

  {#if artists.length}
    <h2 class="section-title">Your favourite artists</h2>
    <div class="grid">
      {#each artists.slice(0, 12) as a (a.id)}
        <Card round image={img(a.images)} title={a.name} subtitle="Artist" onopen={() => ui.go({ name: 'artist', id: a.id })} />
      {/each}
    </div>
  {/if}

  {#if releases.length}
    <h2 class="section-title">New releases</h2>
    <div class="grid">
      {#each releases.slice(0, 12) as a (a.id)}
        <Card image={img(a.images)} title={a.name} subtitle={a.artists.map((x: any) => x.name).join(', ')} onopen={() => ui.go({ name: 'album', id: a.id })} onplay={() => playAlbum(a)} />
      {/each}
    </div>
  {/if}

  {#if ui.playlists.length}
    <h2 class="section-title">Your playlists</h2>
    <div class="grid">
      {#each ui.playlists.slice(0, 18) as p (p.id)}
        <Card image={img(p.images)} title={p.name} subtitle={`By ${p.owner?.display_name ?? ''}`} onopen={() => ui.go({ name: 'playlist', id: p.id })} onplay={() => playPlaylist(p)} />
      {/each}
    </div>
  {/if}
</div>

<style>
  .greet { font-family: var(--font-display); font-size: 32px; margin: 8px 0 18px; letter-spacing: -0.02em; }
  .quick { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 10px; }
  .q { display: flex; align-items: center; gap: 14px; height: 60px; border-radius: var(--radius-sm); background: var(--surface-active); overflow: hidden; text-align: left; transition: background .15s; }
  :root[data-layout='glass'] .q { background: var(--surface); backdrop-filter: var(--blur); border: 1px solid var(--border); }
  .q:hover { background: var(--surface-hover); filter: brightness(1.15); }
  .q img, .liked { width: 60px; height: 60px; object-fit: cover; flex: none; }
  .liked { display: grid; place-items: center; background: linear-gradient(135deg, #4a2be0, #9fd7c8); color: #fff; font-size: 22px; }
  :root[data-layout='glass'] .liked { background: linear-gradient(135deg, var(--accent), #ff9f5a); }
  .liked.alt { background: linear-gradient(135deg, #e8115b, #f59b23); }
  .liked.pod { background: linear-gradient(135deg, #006450, #1db954); }
</style>
