<script lang="ts">
  import CollectionHeader from '../components/CollectionHeader.svelte';
  import TrackList from '../components/TrackList.svelte';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, toItem, entryTrack } from '../lib/spotify';
  import type { QueueItem } from '../lib/types';

  let tracks = $state<QueueItem[]>([]);
  let added = $state<(string | null)[]>([]);
  let loading = $state(true);
  let filter = $state('');
  const uri = 'spotify:user:me:collection';

  $effect(() => {
    spotify.likedTracks().then((items) => {
      const rows = items.map((x: any) => ({ item: toItem(entryTrack(x)), at: x.added_at })).filter((r: any) => r.item);
      tracks = rows.map((r: any) => r.item);
      added = rows.map((r: any) => r.at);
    }).catch((e) => toast(e.message)).finally(() => (loading = false));
  });
  const shown = $derived(filter ? tracks.filter((t) => (t.name + ' ' + t.artists.map((a) => a.name).join(' ')).toLowerCase().includes(filter.toLowerCase())) : tracks);
  const isThis = $derived(player.queue.contextUri === uri);
</script>

<CollectionHeader image={null} kind="Playlist" title="Liked Songs" meta={`${ui.me?.display_name ?? ''} · ${tracks.length} songs`}
  onplay={() => (isThis ? player.toggle() : player.playItems(tracks, 0, 'Liked Songs', uri))} playing={isThis && player.playing}
  onshuffle={() => { if (!player.state.shuffle) player.setShuffle(true); player.playItems(tracks, Math.floor(Math.random() * tracks.length), 'Liked Songs', uri); }}>
  {#snippet actions()}<input class="field filter" placeholder="Find in Liked Songs" bind:value={filter} />{/snippet}
</CollectionHeader>
<div class="page-pad" style="padding-top:0">
  {#if loading}<p class="dim">Loading your Liked Songs…</p>{/if}
  <TrackList tracks={shown} contextName="Liked Songs" contextUri={uri} addedAt={filter ? undefined : added} />
</div>

<style>.filter { width: 220px; margin-left: auto; padding: 7px 12px; font-size: 13px; }</style>
