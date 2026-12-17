<script lang="ts">
  import CollectionHeader from '../components/CollectionHeader.svelte';
  import TrackList from '../components/TrackList.svelte';
  import Card from '../components/Card.svelte';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem } from '../lib/spotify';
  import type { QueueItem } from '../lib/types';

  let { id }: { id: string } = $props();
  let artist = $state<any>(null);
  let top = $state<QueueItem[]>([]);
  let albums = $state<any[]>([]);
  let following = $state(false);
  let showAll = $state(false);
  let group = $state<'album' | 'single' | 'compilation'>('album');

  $effect(() => {
    const current = id;
    artist = null; top = []; albums = []; showAll = false;
    spotify.artist(current).then((a) => (artist = a)).catch((e) => toast(e.message));
    spotify.artistTopTracks(current).then((t: any[]) => (top = t.map((x) => toItem(x)).filter(Boolean) as QueueItem[])).catch(() => {});
    spotify.artistAlbums(current).then((a) => (albums = a)).catch(() => {});
    spotify.isFollowing([current]).then((r) => (following = r[0])).catch(() => {});
  });
  const isThis = $derived(player.queue.contextUri === artist?.uri);
  const shownAlbums = $derived(albums.filter((a) => a.album_group === group || (!a.album_group && a.album_type === group)));

  async function toggleFollow() {
    try { if (following) await spotify.unfollow([id]); else await spotify.follow([id]); following = !following; } catch (e: any) { toast(e.message); }
  }
</script>

{#if artist}
  <CollectionHeader image={img(artist.images, 640)} round kind="Artist" title={artist.name} meta={`${artist.followers?.total?.toLocaleString() ?? 0} followers`}
    onplay={() => (isThis ? player.toggle() : player.playItems(top, 0, artist.name, artist.uri))} playing={isThis && player.playing}
    onshuffle={() => { if (!player.state.shuffle) player.setShuffle(true); player.playItems(top, 0, artist.name, artist.uri); }}>
    {#snippet actions()}<button class="pill" onclick={toggleFollow}>{following ? 'Following' : 'Follow'}</button>{/snippet}
  </CollectionHeader>
  <div class="page-pad" style="padding-top:0">
    <h2 class="section-title">Popular</h2>
    <TrackList tracks={showAll ? top : top.slice(0, 5)} contextName={artist.name} contextUri={artist.uri} showAlbum={false} />
    {#if top.length > 5}<button class="dim more" onclick={() => (showAll = !showAll)}>{showAll ? 'Show less' : 'See more'}</button>{/if}
    <h2 class="section-title">Discography</h2>
    <div class="chips">{#each [['album', 'Albums'], ['single', 'Singles and EPs'], ['compilation', 'Compilations']] as [g, label]}<button class="chip" class:on={group === g} onclick={() => (group = g as typeof group)}>{label}</button>{/each}</div>
    <div class="grid">{#each shownAlbums as a (a.id)}<Card image={img(a.images)} title={a.name} subtitle={`${a.release_date?.slice(0, 4)} · ${a.album_type}`} onopen={() => ui.go({ name: 'album', id: a.id })} />{/each}</div>
  </div>
{:else}
  <p class="page-pad dim">Loading…</p>
{/if}

<style>
  .more { margin: 10px 14px; font-weight: 600; font-size: 13px; }
  .more:hover { color: var(--text); }
  .chips { display: flex; gap: 8px; margin-bottom: 14px; }
</style>
