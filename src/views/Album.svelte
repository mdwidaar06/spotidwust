<script lang="ts">
  import Skeleton from '../components/Skeleton.svelte';
  import CollectionHeader from '../components/CollectionHeader.svelte';
  import TrackList from '../components/TrackList.svelte';
  import Card from '../components/Card.svelte';
  import Icon from '../components/Icon.svelte';
  import { ui, toast, fmt } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem } from '../lib/spotify';
  import type { QueueItem } from '../lib/types';

  let { id }: { id: string } = $props();
  let album = $state<any>(null);
  let tracks = $state<QueueItem[]>([]);
  let saved = $state(false);
  let more = $state<any[]>([]);

  $effect(() => {
    const current = id;
    album = null; tracks = []; more = [];
    (async () => {
      try {
        const a = await spotify.album(current);
        album = a;
        tracks = (await spotify.albumTracks(current)).map((t: any) => toItem(t, a)).filter(Boolean) as QueueItem[];
        spotify.containsAlbums([current]).then((r) => (saved = r[0])).catch(() => {});
        if (a.artists[0]) spotify.artistAlbums(a.artists[0].id).then((r) => (more = r.filter((x: any) => x.id !== current).slice(0, 8))).catch(() => {});
      } catch (e: any) { toast(e.message); }
    })();
  });
  const total = $derived(tracks.reduce((s, t) => s + t.durationMs, 0));
  const isThis = $derived(player.queue.contextUri === album?.uri);

  async function toggleSave() {
    try { if (saved) await spotify.removeAlbums([id]); else await spotify.saveAlbums([id]); saved = !saved; toast(saved ? 'Saved to Your Library' : 'Removed from Your Library'); } catch (e: any) { toast(e.message); }
  }
</script>

{#if album}
  <CollectionHeader image={img(album.images, 640)} kind={album.album_type === 'single' ? 'Single' : album.album_type === 'compilation' ? 'Compilation' : 'Album'} title={album.name}
    meta={`${album.artists.map((a: any) => a.name).join(', ')} · ${album.release_date?.slice(0, 4)} · ${tracks.length} songs, ${fmt(total)}`}
    onplay={() => (isThis ? player.toggle() : player.playItems(tracks, 0, album.name, album.uri))} playing={isThis && player.playing}
    onshuffle={() => { if (!player.state.shuffle) player.setShuffle(true); player.playItems(tracks, 0, album.name, album.uri); }}>
    {#snippet actions()}
      <button class="icon-btn" class:on={saved} aria-label="Save album" onclick={toggleSave}><Icon name={saved ? 'check' : 'plus'} size={24} /></button>
      {#each album.artists as a}<button class="pill" onclick={() => ui.go({ name: 'artist', id: a.id })}>{a.name}</button>{/each}
    {/snippet}
  </CollectionHeader>
  <div class="page-pad" style="padding-top:0">
    <TrackList tracks={tracks} contextName={album.name} contextUri={album.uri} showAlbum={false} showCover={false} />
    <p class="dim small">{album.release_date} {#each album.copyrights ?? [] as c}<br />{c.text}{/each}</p>
    {#if more.length}
      <h2 class="section-title">More by {album.artists[0].name}</h2>
      <div class="grid">{#each more as a (a.id)}<Card image={img(a.images)} title={a.name} subtitle={a.release_date?.slice(0, 4)} onopen={() => ui.go({ name: 'album', id: a.id })} />{/each}</div>
    {/if}
  </div>
{:else}
  <div class="page-pad"><Skeleton /></div>
{/if}

<style>.small { font-size: 12px; margin-top: 24px; }</style>
