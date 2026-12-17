<script lang="ts">
  import { glide } from '../lib/motion';
  import Skeleton from '../components/Skeleton.svelte';
  import CollectionHeader from '../components/CollectionHeader.svelte';
  import TrackList from '../components/TrackList.svelte';
  import Card from '../components/Card.svelte';
  import Icon from '../components/Icon.svelte';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, api, img, toItem } from '../lib/spotify';
  import { writeText } from '../lib/clipboard';
  import type { QueueItem } from '../lib/types';

  let { id }: { id: string } = $props();
  let artist = $state<any>(null);
  let top = $state<QueueItem[]>([]);
  let topLoading = $state(true);
  let releases = $state<any[]>([]);
  let related = $state<any[]>([]);
  let following = $state(false);
  let showAll = $state(false);
  type Group = 'popular' | 'album' | 'single' | 'compilation' | 'appears_on';
  let group = $state<Group>('popular');

  $effect(() => {
    const current = id;
    artist = null; top = []; releases = []; related = []; showAll = false; group = 'popular'; topLoading = true;
    (async () => {
      try {
        const a = await spotify.artist(current);
        if (current !== id) return;
        artist = a;
        spotify.artistTopTracks(current, a.name)
          .then((t: any[]) => current === id && (top = t.map((x) => toItem(x)).filter(Boolean) as QueueItem[]))
          .catch(() => {})
          .finally(() => (topLoading = false));
      } catch (e: any) { toast(e.message); }
    })();
    spotify.artistAlbums(current).then((list) => current === id && (releases = list)).catch(() => {});
    spotify.isFollowing([current]).then((r) => (following = !!r[0])).catch(() => {});
    // Closed to most new developer apps; shown only when Spotify answers.
    api(`/artists/${current}/related-artists`).then((r: any) => current === id && (related = (r?.artists ?? []).slice(0, 12))).catch(() => {});
  });

  const isThis = $derived(!!artist && player.queue.contextUri === artist.uri);
  const groupOf = (a: any) => a.album_group ?? a.album_type;
  const byDate = (list: any[]) => [...list].sort((a, b) => (b.release_date ?? '').localeCompare(a.release_date ?? ''));
  const own = $derived(releases.filter((a) => groupOf(a) !== 'appears_on'));
  const latest = $derived(byDate(own)[0]);
  const shown = $derived(group === 'popular' ? byDate(own).slice(0, 12) : byDate(releases.filter((a) => groupOf(a) === group)));
  const counts = $derived({
    album: releases.filter((a) => groupOf(a) === 'album').length,
    single: releases.filter((a) => groupOf(a) === 'single').length,
    compilation: releases.filter((a) => groupOf(a) === 'compilation').length,
    appears_on: releases.filter((a) => groupOf(a) === 'appears_on').length,
  });
  const groups: [Group, string][] = [['popular', 'Latest releases'], ['album', 'Albums'], ['single', 'Singles and EPs'], ['compilation', 'Compilations'], ['appears_on', 'Appears on']];
  const meta = $derived.by(() => {
    if (!artist) return '';
    const parts: string[] = [];
    if (artist.followers?.total) parts.push(`${artist.followers.total.toLocaleString()} followers`);
    if (artist.genres?.length) parts.push(artist.genres.slice(0, 3).join(', '));
    return parts.join(' · ');
  });

  async function toggleFollow() {
    try {
      if (following) await spotify.unfollow([id]); else await spotify.follow([id]);
      following = !following;
      toast(following ? `Following ${artist.name}` : `Unfollowed ${artist.name}`);
    } catch (e: any) { toast(e.message); }
  }

  /** Plays the popular songs, then every album and single, newest first. */
  async function playAll(shuffle = false) {
    if (isThis && !shuffle) return player.toggle();
    if (shuffle !== player.state.shuffle) await player.setShuffle(shuffle);
    if (!shuffle) return player.playItems(top, 0, artist.name, artist.uri);
    try {
      const albums = byDate(own.filter((a) => groupOf(a) !== 'compilation')).slice(0, 15);
      const lists = await Promise.all(albums.map(async (a) => (await spotify.albumTracks(a.id)).map((t: any) => toItem(t, a))));
      const seen = new Set(top.map((t) => t.uri));
      const all = [...top, ...lists.flat().filter((t): t is QueueItem => !!t && t.artists.some((x) => x.id === id) && !seen.has(t.uri) && !!seen.add(t.uri))];
      player.playItems(all, Math.floor(Math.random() * all.length), artist.name, artist.uri);
    } catch (e: any) { toast(e.message); }
  }

  async function playRelease(a: any) {
    const tracks = (await spotify.albumTracks(a.id)).map((t: any) => toItem(t, a)).filter(Boolean) as QueueItem[];
    player.playItems(tracks, 0, a.name, a.uri);
  }
</script>

{#if artist}
  <CollectionHeader image={img(artist.images, 640)} round kind="Artist" title={artist.name} {meta}
    onplay={() => playAll()} playing={isThis && player.playing} onshuffle={() => playAll(true)}>
    {#snippet actions()}
      <button class="pill" class:on={following} onclick={toggleFollow}>{following ? 'Following' : 'Follow'}</button>
      <button class="icon-btn" aria-label="Copy link to artist" title="Copy link" onclick={() => { writeText(`https://open.spotify.com/artist/${id}`); toast('Link copied'); }}><Icon name="link" /></button>
    {/snippet}
  </CollectionHeader>
  <div class="page-pad" style="padding-top:0">
    <div class="top-row">
      <section class="popular">
        <h2 class="section-title">Popular</h2>
        {#if top.length}
          <TrackList tracks={showAll ? top : top.slice(0, 5)} contextName={artist.name} contextUri={artist.uri} showAlbum={false} />
          {#if top.length > 5}<button class="dim more" onclick={() => (showAll = !showAll)}>{showAll ? 'Show less' : 'See more'}</button>{/if}
        {:else}
          <p class="dim">{topLoading ? 'Loading…' : 'Spotify has no popular songs for this artist.'}</p>
        {/if}
      </section>
      {#if latest}
        <section class="latest">
          <h2 class="section-title">Latest release</h2>
          <button class="release glass" onclick={() => ui.go({ name: 'album', id: latest.id })}>
            <img src={img(latest.images, 300) ?? ''} alt="" />
            <span><b class="ellipsis">{latest.name}</b><span class="dim">{latest.release_date ? new Date(latest.release_date).toLocaleDateString(undefined, { day: latest.release_date_precision === 'day' ? 'numeric' : undefined, month: latest.release_date_precision === 'year' ? undefined : 'short', year: 'numeric' }) : ''}</span><span class="dim cap">{latest.album_type} · {latest.total_tracks} {latest.total_tracks === 1 ? 'song' : 'songs'}</span></span>
          </button>
        </section>
      {/if}
    </div>

    <h2 class="section-title">Discography</h2>
    <div class="chips" use:glide>
      {#each groups as [g, label]}
        {#if g === 'popular' || counts[g as Exclude<Group, 'popular'>]}
          <button class="chip" class:on={group === g} onclick={() => (group = g)}>{label}</button>
        {/if}
      {/each}
    </div>
    {#if !releases.length}<p class="dim">Loading releases…</p>{/if}
    <div class="grid">
      {#each shown as a (a.id)}
        <Card image={img(a.images)} title={a.name} subtitle={group === 'appears_on' ? a.artists.map((x: any) => x.name).join(', ') : `${a.release_date?.slice(0, 4) ?? ''} · ${a.album_type}`} onopen={() => ui.go({ name: 'album', id: a.id })} onplay={() => playRelease(a)} />
      {/each}
    </div>

    {#if related.length}
      <h2 class="section-title">Fans also like</h2>
      <div class="grid">{#each related as r (r.id)}<Card round image={img(r.images)} title={r.name} subtitle="Artist" onopen={() => ui.go({ name: 'artist', id: r.id })} />{/each}</div>
    {/if}

    {#if artist.images?.length}
      <h2 class="section-title">About</h2>
      <div class="about glass" style={`background-image:linear-gradient(to top, rgba(0,0,0,.75), rgba(0,0,0,.1)), url('${img(artist.images, 640)}')`}>
        <div>
          {#if artist.followers?.total}<b>{artist.followers.total.toLocaleString()}</b> followers<br />{/if}
          {#if artist.genres?.length}<span>{artist.genres.join(' · ')}</span><br />{/if}
          <span class="small">{counts.album} albums · {counts.single} singles and EPs{counts.appears_on ? ` · appears on ${counts.appears_on} more` : ''}</span>
        </div>
      </div>
    {/if}
  </div>
{:else}
  <div class="page-pad"><Skeleton /></div>
{/if}

<style>
  .more { margin: 10px 14px; font-weight: 600; font-size: 13px; }
  .more:hover { color: var(--text); }
  .chips { display: inline-flex; flex-wrap: wrap; gap: 2px; margin-bottom: 14px; }
  .top-row { display: grid; grid-template-columns: 3fr minmax(240px, 1fr); gap: 24px; align-items: start; }
  .popular { min-width: 0; }
  .release { display: flex; flex-direction: column; gap: 12px; padding: 16px; width: 100%; text-align: left; }
  .release:hover { background: var(--surface-hover); }
  .release img { width: 100%; aspect-ratio: 1; object-fit: cover; border-radius: 8px; box-shadow: var(--shadow); }
  .release > span { display: flex; flex-direction: column; gap: 3px; min-width: 0; font-size: 13px; }
  .release b { font-size: 16px; }
  .cap { text-transform: capitalize; }
  .about { height: 320px; background-size: cover; background-position: center 30%; display: flex; align-items: flex-end; padding: 28px; color: #fff; line-height: 1.7; font-size: 15px; overflow: hidden; }
  .small { font-size: 13px; opacity: .85; }
  @media (max-width: 1100px) { .top-row { grid-template-columns: 1fr; } .release { flex-direction: row; } .release img { width: 120px; } }
</style>
