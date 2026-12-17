<script lang="ts">
  import CollectionHeader from '../components/CollectionHeader.svelte';
  import TrackList from '../components/TrackList.svelte';
  import Icon from '../components/Icon.svelte';
  import { ui, toast, fmt } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem } from '../lib/spotify';
  import type { QueueItem } from '../lib/types';

  let { id }: { id: string } = $props();
  let info = $state<any>(null);
  let tracks = $state<QueueItem[]>([]);
  let added = $state<(string | null)[]>([]);
  let loading = $state(true);
  let filter = $state('');
  let editing = $state(false);
  let name = $state('');
  let desc = $state('');
  let snapshot = $state<string | undefined>();

  async function load() {
    loading = true;
    try {
      const [p, items] = await Promise.all([spotify.playlist(id), spotify.playlistTracks(id)]);
      info = p;
      snapshot = p.snapshot_id;
      const rows = items.map((x: any) => ({ item: toItem(x.track), at: x.added_at })).filter((r: any) => r.item);
      tracks = rows.map((r: any) => r.item);
      added = rows.map((r: any) => r.at);
    } catch (e: any) { toast(e.message); }
    loading = false;
  }
  $effect(() => { id; load(); });

  const owned = $derived(!!info && (info.owner?.id === ui.me?.id || info.collaborative));
  const total = $derived(tracks.reduce((s, t) => s + t.durationMs, 0));
  const shown = $derived(filter ? tracks.filter((t) => (t.name + ' ' + t.artists.map((a) => a.name).join(' ') + ' ' + (t.album?.name ?? '')).toLowerCase().includes(filter.toLowerCase())) : tracks);
  const isThis = $derived(player.queue.contextUri === info?.uri);
  const following = $derived(ui.playlists.some((p) => p.id === id));

  async function reorder(from: number, to: number) {
    if (filter) return toast('Clear the filter to reorder');
    const moved = tracks[from];
    const next = tracks.slice(); next.splice(from, 1); next.splice(to, 0, moved);
    const nextAdded = added.slice(); const [a] = nextAdded.splice(from, 1); nextAdded.splice(to, 0, a);
    tracks = next; added = nextAdded;
    try { await spotify.reorderPlaylist(id, from, to > from ? to + 1 : to); } catch (e: any) { toast(e.message); load(); }
  }

  async function saveDetails() {
    try { await spotify.updatePlaylist(id, { name, description: desc }); info = { ...info, name, description: desc }; ui.playlists = ui.playlists.map((p) => (p.id === id ? { ...p, name } : p)); editing = false; }
    catch (e: any) { toast(e.message); }
  }

  async function toggleFollow() {
    try {
      if (following) { await spotify.unfollowPlaylist(id); ui.playlists = ui.playlists.filter((p) => p.id !== id); toast('Removed from Your Library'); }
      else { await spotify.followPlaylist(id); ui.playlists = [info, ...ui.playlists]; toast('Saved to Your Library'); }
    } catch (e: any) { toast(e.message); }
  }

  function play(shuffle = false) {
    if (isThis) return player.toggle();
    if (shuffle && !player.state.shuffle) player.setShuffle(true);
    player.playItems(tracks, shuffle ? Math.floor(Math.random() * tracks.length) : 0, info?.name, info?.uri);
  }
</script>

{#if info}
  <CollectionHeader image={img(info.images, 640)} kind={info.public ? 'Public playlist' : 'Playlist'} title={info.name} description={info.description}
    meta={`${info.owner?.display_name ?? ''} · ${tracks.length} songs, ${fmt(total)}`} onplay={() => play()} playing={isThis && player.playing} onshuffle={() => play(true)}>
    {#snippet actions()}
      {#if !owned}<button class="icon-btn" class:on={following} aria-label="Save to library" onclick={toggleFollow}><Icon name={following ? 'check' : 'plus'} size={24} /></button>{/if}
      {#if owned}<button class="icon-btn" aria-label="Edit details" onclick={() => { name = info.name; desc = info.description ?? ''; editing = true; }}><Icon name="edit" /></button>{/if}
      <input class="field filter" placeholder="Find in playlist" bind:value={filter} />
    {/snippet}
  </CollectionHeader>
  <div class="page-pad list">
    {#if loading}<p class="dim">Loading songs…</p>{/if}
    <TrackList tracks={shown} contextName={info.name} contextUri={info.uri} playlistId={id} {owned} {snapshot} addedAt={filter ? undefined : added} onReorder={owned ? reorder : undefined} onRemoved={load} />
    {#if !loading && !tracks.length}<p class="dim">This playlist is empty. Right-click any song and choose “Add to playlist”, or drag songs onto it in Your Library.</p>{/if}
  </div>
{:else if loading}
  <p class="page-pad dim">Loading…</p>
{/if}

{#if editing}
  <div class="modal-scrim" role="presentation" onclick={() => (editing = false)}></div>
  <form class="modal glass" onsubmit={(e) => { e.preventDefault(); saveDetails(); }}>
    <h3>Edit details</h3>
    <input class="field" bind:value={name} maxlength="100" placeholder="Name" />
    <textarea class="field" bind:value={desc} rows="4" maxlength="300" placeholder="Add an optional description"></textarea>
    <div class="row"><button type="button" class="pill" onclick={() => (editing = false)}>Cancel</button><button class="pill primary">Save</button></div>
  </form>
{/if}

<style>
  .list { padding-top: 0; }
  .filter { width: 220px; margin-left: auto; padding: 7px 12px; font-size: 13px; }
  .modal-scrim { position: fixed; inset: 0; background: rgba(0,0,0,.5); z-index: 80; }
  .modal { position: fixed; z-index: 81; left: 50%; top: 50%; transform: translate(-50%, -50%); width: 480px; padding: 24px; display: flex; flex-direction: column; gap: 12px; background: var(--surface-strong); }
  .modal h3 { margin: 0 0 4px; }
  textarea { resize: none; }
  .row { display: flex; justify-content: flex-end; gap: 10px; }
</style>
