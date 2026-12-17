<script lang="ts">
  import Skeleton from '../components/Skeleton.svelte';
  import CollectionHeader from '../components/CollectionHeader.svelte';
  import TrackList from '../components/TrackList.svelte';
  import Icon from '../components/Icon.svelte';
  import { ui, toast, fmt } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem, entryTrack } from '../lib/spotify';
  import { writeText } from '../lib/clipboard';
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
  let isPublic = $state(false);
  let collaborative = $state(false);
  let coverData = $state<string | null>(null);
  let sort = $state<'custom' | 'title' | 'artist' | 'album' | 'added' | 'duration'>('custom');
  let finder = $state('');
  let found = $state<QueueItem[]>([]);
  let findTimer: number | undefined;

  async function load() {
    loading = true;
    try {
      const [p, items] = await Promise.all([spotify.playlist(id), spotify.playlistTracks(id)]);
      info = p;
      snapshot = p.snapshot_id;
      const rows = items.map((x: any) => ({ item: toItem(entryTrack(x)), at: x.added_at })).filter((r: any) => r.item);
      tracks = rows.map((r: any) => r.item);
      added = rows.map((r: any) => r.at);
    } catch (e: any) { toast(e.message); }
    loading = false;
  }
  $effect(() => { id; load(); });

  const owned = $derived(!!info && (info.owner?.id === ui.me?.id || info.collaborative));
  const total = $derived(tracks.reduce((s, t) => s + t.durationMs, 0));
  const filtered = $derived(filter ? tracks.filter((t) => (t.name + ' ' + t.artists.map((a) => a.name).join(' ') + ' ' + (t.album?.name ?? '')).toLowerCase().includes(filter.toLowerCase())) : tracks);
  const shown = $derived.by(() => {
    if (sort === 'custom') return filtered;
    const by: Record<string, (t: QueueItem) => string | number> = {
      title: (t) => t.name.toLowerCase(),
      artist: (t) => (t.artists[0]?.name ?? t.show?.name ?? '').toLowerCase(),
      album: (t) => (t.album?.name ?? '').toLowerCase(),
      added: (t) => added[tracks.indexOf(t)] ?? '',
      duration: (t) => t.durationMs,
    };
    const key = by[sort];
    const out = [...filtered].sort((a, b) => (key(a) < key(b) ? -1 : key(a) > key(b) ? 1 : 0));
    return sort === 'added' ? out.reverse() : out;
  });
  const shownAdded = $derived(shown.map((t) => added[tracks.indexOf(t)] ?? null));
  const isThis = $derived(player.queue.contextUri === info?.uri);
  const following = $derived(ui.playlists.some((p) => p.id === id));

  async function reorder(from: number, to: number) {
    if (filter || sort !== 'custom') return toast('Clear the filter and use custom order to reorder');
    const moved = tracks[from];
    const next = tracks.slice(); next.splice(from, 1); next.splice(to, 0, moved);
    const nextAdded = added.slice(); const [a] = nextAdded.splice(from, 1); nextAdded.splice(to, 0, a);
    tracks = next; added = nextAdded;
    try { await spotify.reorderPlaylist(id, from, to > from ? to + 1 : to); } catch (e: any) { toast(e.message); load(); }
  }

  function startEditing() {
    name = info.name; desc = info.description ?? ''; isPublic = !!info.public; collaborative = !!info.collaborative; coverData = null; editing = true;
  }

  /** Shrinks a picked image to a square JPEG under Spotify's 256 KB limit. */
  async function pickCover(e: Event) {
    const file = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!file) return;
    const bitmap = await createImageBitmap(file);
    const side = Math.min(bitmap.width, bitmap.height);
    for (const [size, quality] of [[640, 0.9], [640, 0.75], [480, 0.7], [300, 0.7]] as const) {
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = size;
      canvas.getContext('2d')!.drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, size, size);
      const data = canvas.toDataURL('image/jpeg', quality).split(',')[1];
      if (data.length * 0.75 < 250_000) { coverData = data; return; }
    }
    toast('That picture is too large');
  }

  async function saveDetails() {
    try {
      const body: any = { name, description: desc };
      if (info.owner?.id === ui.me?.id) {
        // Collaborative playlists can't be public.
        body.public = collaborative ? false : isPublic;
        body.collaborative = collaborative;
      }
      await spotify.updatePlaylist(id, body);
      if (coverData) await spotify.uploadPlaylistCover(id, coverData);
      info = { ...info, ...body, images: coverData ? [{ url: `data:image/jpeg;base64,${coverData}`, width: 640 }] : info.images };
      ui.playlists = ui.playlists.map((p) => (p.id === id ? { ...p, name, images: info.images } : p));
      editing = false;
      toast('Saved');
    } catch (e: any) { toast(e.message); }
  }

  async function deletePlaylist() {
    if (!confirm(`Remove “${info.name}” from Your Library? Spotify keeps playlists you made, so you can still find it by link.`)) return;
    try {
      await spotify.unfollowPlaylist(id);
      ui.playlists = ui.playlists.filter((p) => p.id !== id);
      editing = false;
      toast('Removed from Your Library');
      ui.go({ name: 'library' });
    } catch (e: any) { toast(e.message); }
  }

  function find() {
    clearTimeout(findTimer);
    const q = finder.trim();
    if (!q) { found = []; return; }
    findTimer = window.setTimeout(async () => {
      try { found = ((await spotify.search(q, 'track', 10)) as any).tracks.items.map((t: any) => toItem(t)).filter(Boolean); } catch (e: any) { toast(e.message); }
    }, 300);
  }
  async function addFound(t: QueueItem) {
    try { await spotify.addToPlaylist(id, [t.uri]); toast(`Added to ${info.name}`); load(); } catch (e: any) { toast(e.message); }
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
    meta={`${info.owner?.display_name ?? ''}${info.followers?.total ? ` · ${info.followers.total.toLocaleString()} saves` : ''} · ${tracks.length} songs, ${fmt(total)}`} onplay={() => play()} playing={isThis && player.playing} onshuffle={() => play(true)}>
    {#snippet actions()}
      {#if !owned}<button class="icon-btn" class:on={following} aria-label="Save to library" onclick={toggleFollow}><Icon name={following ? 'check' : 'plus'} size={24} /></button>{/if}
      {#if owned}<button class="icon-btn" aria-label="Edit details" title="Edit details" onclick={startEditing}><Icon name="edit" /></button>{/if}
      <button class="icon-btn" aria-label="Copy link" title="Copy link" onclick={() => { writeText(`https://open.spotify.com/playlist/${id}`); toast('Link copied'); }}><Icon name="link" /></button>
      <input class="field filter" placeholder="Find in playlist" bind:value={filter} />
      <select class="field sort" bind:value={sort} aria-label="Sort by">
        <option value="custom">Custom order</option><option value="title">Title</option><option value="artist">Artist</option>
        <option value="album">Album</option><option value="added">Date added</option><option value="duration">Duration</option>
      </select>
    {/snippet}
  </CollectionHeader>
  <div class="page-pad list">
    {#if loading}<p class="dim">Loading songs…</p>{/if}
    <TrackList tracks={shown} contextName={info.name} contextUri={info.uri} playlistId={id} {owned} {snapshot} addedAt={shownAdded} onReorder={owned && sort === 'custom' && !filter ? reorder : undefined} onRemoved={load} />
    {#if !loading && !tracks.length}<p class="dim">This playlist is empty. Search below, right-click any song and choose “Add to playlist”, or drag songs onto it in Your Library.</p>{/if}
    {#if owned}
      <section class="finder">
        <h2 class="section-title">Let's find something for your playlist</h2>
        <input class="field" placeholder="Search for songs" bind:value={finder} oninput={find} />
        {#each found as t (t.uri)}
          <div class="found">
            <img src={t.image ?? ''} alt="" />
            <span class="ellipsis"><b class="ellipsis">{t.name}</b><small class="dim ellipsis">{t.artists.map((a) => a.name).join(', ')}</small></span>
            <span class="dim ellipsis album">{t.album?.name ?? ''}</span>
            <button class="pill" onclick={() => addFound(t)}>Add</button>
          </div>
        {/each}
      </section>
    {/if}
  </div>
{:else if loading}
  <div class="page-pad"><Skeleton /></div>
{/if}

{#if editing}
  <div class="modal-scrim" role="presentation" onclick={() => (editing = false)}></div>
  <form class="modal glass" onsubmit={(e) => { e.preventDefault(); saveDetails(); }}>
    <h3>Edit details</h3>
    <div class="edit">
      <label class="cover" title="Choose a picture">
        <img src={coverData ? `data:image/jpeg;base64,${coverData}` : img(info.images, 300) ?? ''} alt="" />
        <span>Choose picture</span>
        <input type="file" accept="image/jpeg,image/png,image/webp" onchange={pickCover} hidden />
      </label>
      <div class="fields">
        <input class="field" bind:value={name} maxlength="100" placeholder="Name" />
        <textarea class="field" bind:value={desc} rows="4" maxlength="300" placeholder="Add an optional description"></textarea>
      </div>
    </div>
    {#if info.owner?.id === ui.me?.id}
      <label class="check"><input type="checkbox" bind:checked={isPublic} disabled={collaborative} /> Public (shown on your profile)</label>
      <label class="check"><input type="checkbox" bind:checked={collaborative} /> Collaborative (people you share it with can add songs)</label>
    {/if}
    <div class="row">
      {#if info.owner?.id === ui.me?.id}<button type="button" class="pill danger" onclick={deletePlaylist}>Delete</button>{/if}
      <span class="grow"></span>
      <button type="button" class="pill" onclick={() => (editing = false)}>Cancel</button><button class="pill primary">Save</button>
    </div>
  </form>
{/if}

<style>
  .list { padding-top: 0; }
  .filter { width: 220px; margin-left: auto; padding: 7px 12px; font-size: 13px; }
  .modal-scrim { position: fixed; inset: 0; background: rgba(0,0,0,.5); z-index: 80; }
  .modal { position: fixed; z-index: 81; left: 50%; top: 50%; transform: translate(-50%, -50%); width: 560px; padding: 24px; display: flex; flex-direction: column; gap: 12px; background: var(--surface-strong); }
  .modal h3 { margin: 0 0 4px; }
  textarea { resize: none; }
  .row { display: flex; justify-content: flex-end; gap: 10px; }
  .grow { flex: 1; }
  .sort { width: auto; padding: 7px 12px; font-size: 13px; }
  .edit { display: flex; gap: 14px; }
  .cover { position: relative; width: 150px; height: 150px; flex: none; cursor: pointer; border-radius: 8px; overflow: hidden; background: var(--surface-active); }
  .cover img { width: 100%; height: 100%; object-fit: cover; }
  .cover span { position: absolute; inset: 0; display: grid; place-items: center; background: rgba(0,0,0,.55); color: #fff; font-size: 13px; font-weight: 600; opacity: 0; transition: opacity .15s; }
  .cover:hover span { opacity: 1; }
  .fields { flex: 1; display: flex; flex-direction: column; gap: 10px; }
  .check { display: flex; gap: 8px; align-items: center; font-size: 14px; }
  .danger { color: #ff6b6b; }
  .finder { margin-top: 32px; display: flex; flex-direction: column; gap: 6px; }
  .finder .field { max-width: 420px; margin-bottom: 8px; }
  .found { display: grid; grid-template-columns: 40px minmax(160px, 2fr) minmax(100px, 1fr) auto; gap: 12px; align-items: center; padding: 6px 8px; border-radius: var(--radius-sm); }
  .found:hover { background: var(--surface-hover); }
  .found img { width: 40px; height: 40px; border-radius: 4px; object-fit: cover; }
  .found > span:first-of-type { display: flex; flex-direction: column; min-width: 0; }
  .album { font-size: 13px; }
</style>
