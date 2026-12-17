<script lang="ts">
  import { glide } from '../lib/motion';
  import Skeleton from '../components/Skeleton.svelte';
  import { untrack } from 'svelte';
  import Card from '../components/Card.svelte';
  import { ui } from '../lib/ui.svelte';
  import { spotify, img } from '../lib/spotify';

  type Tab = 'playlists' | 'albums' | 'artists' | 'podcasts';
  let { tab: initial = 'playlists' }: { tab?: string } = $props();
  let tab = $state<Tab>(untrack(() => (['playlists', 'albums', 'artists', 'podcasts'].includes(initial) ? initial : 'playlists') as Tab));
  let sort = $state<'recent' | 'alpha' | 'creator'>('recent');
  let filter = $state('');
  let albums = $state<any[]>([]);
  let artists = $state<any[]>([]);
  let shows = $state<any[]>([]);
  let loading = $state(false);
  $effect(() => {
    const t = tab;
    const done = () => (loading = false);
    if (t === 'albums' && !albums.length) { loading = true; spotify.savedAlbums().then((a) => (albums = a.map((x: any) => ({ ...(x.album ?? x.item), added_at: x.added_at })))).catch(() => {}).finally(done); }
    if (t === 'artists' && !artists.length) { loading = true; spotify.followedArtists().then((a) => (artists = a)).catch(() => {}).finally(done); }
    if (t === 'podcasts' && !shows.length) { loading = true; spotify.savedShows().then((a) => (shows = a.map((x: any) => ({ ...(x.show ?? x.item), added_at: x.added_at })))).catch(() => {}).finally(done); }
  });

  type Row = { id: string; image: string | null; title: string; sub: string; creator: string; round?: boolean; open: () => void };
  const rows = $derived.by((): Row[] => {
    let out: Row[] = [];
    if (tab === 'playlists') out = ui.playlists.map((p) => ({ id: p.id, image: img(p.images), title: p.name, sub: `By ${p.owner?.display_name ?? ''}`, creator: p.owner?.display_name ?? '', open: () => ui.go({ name: 'playlist', id: p.id }) }));
    else if (tab === 'albums') out = albums.map((a) => ({ id: a.id, image: img(a.images), title: a.name, sub: a.artists.map((x: any) => x.name).join(', '), creator: a.artists[0]?.name ?? '', open: () => ui.go({ name: 'album', id: a.id }) }));
    else if (tab === 'artists') out = artists.map((a) => ({ id: a.id, image: img(a.images), title: a.name, sub: 'Artist', creator: a.name, round: true, open: () => ui.go({ name: 'artist', id: a.id }) }));
    else out = shows.map((s) => ({ id: s.id, image: img(s.images), title: s.name, sub: s.publisher, creator: s.publisher ?? '', open: () => ui.go({ name: 'show', id: s.id }) }));
    const f = filter.toLowerCase();
    if (f) out = out.filter((r) => (r.title + ' ' + r.sub).toLowerCase().includes(f));
    if (sort === 'alpha') out = [...out].sort((a, b) => a.title.localeCompare(b.title));
    if (sort === 'creator') out = [...out].sort((a, b) => a.creator.localeCompare(b.creator) || a.title.localeCompare(b.title));
    return out;
  });
</script>

<div class="page-pad">
  <h2 class="section-title">Your Library</h2>
  <div class="bar">
    <div class="chips" use:glide>{#each ['playlists', 'albums', 'artists', 'podcasts'] as t}<button class="chip" class:on={tab === t} onclick={() => (tab = t as Tab)}>{t[0].toUpperCase() + t.slice(1)}</button>{/each}</div>
    <input class="field filter" placeholder="Filter" bind:value={filter} />
    <select class="field sort" bind:value={sort} aria-label="Sort by">
      <option value="recent">Recently added</option>
      <option value="alpha">Alphabetical</option>
      <option value="creator">Creator</option>
    </select>
  </div>
  {#if loading}<Skeleton kind="grid" rows={12} />{/if}
  <div class="grid">
    {#if tab === 'playlists' && !filter}
      <Card image={null} title="Liked Songs" subtitle="Your saved songs" onopen={() => ui.go({ name: 'liked' })} />
    {/if}
    {#if tab === 'podcasts' && !filter}
      <Card image={null} title="Your Episodes" subtitle="Saved episodes" onopen={() => ui.go({ name: 'episodes' })} />
    {/if}
    {#each rows as r (r.id)}<Card image={r.image} title={r.title} subtitle={r.sub} round={r.round} onopen={r.open} />{/each}
  </div>
  {#if !loading && !rows.length && filter}<p class="dim">Nothing in your {tab} matches “{filter}”.</p>{/if}
</div>

<style>
  .bar { display: flex; align-items: center; gap: 10px; margin-bottom: 18px; flex-wrap: wrap; }
  .chips { display: inline-flex; gap: 2px; margin-right: auto; }
  .filter { width: 200px; padding: 7px 12px; font-size: 13px; }
  .sort { width: auto; padding: 7px 12px; font-size: 13px; }
</style>
