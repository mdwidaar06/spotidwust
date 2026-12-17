<script lang="ts">
  import { thumb } from '../lib/spotify';
  import { glide } from '../lib/motion';
  import Icon from './Icon.svelte';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem } from '../lib/spotify';

  let { collapsed = false, ontoggle }: { collapsed?: boolean; ontoggle?: () => void } = $props();
  let filter = $state('');
  let kind = $state<'all' | 'playlists' | 'albums' | 'artists'>('all');
  let albums = $state<any[]>([]);
  let artists = $state<any[]>([]);
  let loadedExtra = false;

  $effect(() => {
    if ((kind === 'albums' || kind === 'artists' || kind === 'all') && !loadedExtra && ui.me) {
      loadedExtra = true;
      spotify.savedAlbums().then((a) => (albums = a.map((x: any) => x.album))).catch(() => {});
      spotify.followedArtists().then((a) => (artists = a)).catch(() => {});
    }
  });

  type Row = { key: string; image: string | null; title: string; sub: string; round?: boolean; open: () => void; playable?: () => Promise<void>; uri?: string };
  const rows = $derived.by((): Row[] => {
    const f = filter.toLowerCase();
    const out: Row[] = [];
    if (kind === 'all' || kind === 'playlists') {
      out.push({ key: 'liked', image: null, title: 'Liked Songs', sub: 'Playlist', open: () => ui.go({ name: 'liked' }), uri: 'liked' });
      for (const p of ui.playlists) out.push({ key: p.id, image: img(p.images, 64), title: p.name, sub: `Playlist · ${p.owner?.display_name ?? ''}`, open: () => ui.go({ name: 'playlist', id: p.id }), uri: p.uri });
    }
    if (kind === 'all' || kind === 'albums') for (const a of albums) out.push({ key: a.id, image: img(a.images, 64), title: a.name, sub: `Album · ${a.artists.map((x: any) => x.name).join(', ')}`, open: () => ui.go({ name: 'album', id: a.id }), uri: a.uri });
    if (kind === 'all' || kind === 'artists') for (const a of artists) out.push({ key: a.id, image: img(a.images, 64), title: a.name, sub: 'Artist', round: true, open: () => ui.go({ name: 'artist', id: a.id }), uri: a.uri });
    return f ? out.filter((r) => r.title.toLowerCase().includes(f) || r.sub.toLowerCase().includes(f)) : out;
  });

  async function createPlaylist() {
    if (!ui.me) return;
    try {
      const p = await spotify.createPlaylist(ui.me.id, `My Playlist #${ui.playlists.filter((x) => x.owner?.id === ui.me.id).length + 1}`);
      ui.playlists = [p, ...ui.playlists];
      ui.go({ name: 'playlist', id: p.id });
    } catch (e: any) { toast(e.message); }
  }

  let dropTarget = $state<string | null>(null);
  async function dropOn(e: DragEvent, row: Row) {
    e.preventDefault();
    dropTarget = null;
    const uri = e.dataTransfer?.getData('text/plain');
    if (!uri || !uri.startsWith('spotify:track:')) return;
    try {
      if (row.uri === 'liked') await spotify.saveTracks([uri.split(':')[2]]);
      else if (row.key && row.sub.startsWith('Playlist')) await spotify.addToPlaylist(row.key, [uri]);
      else return;
      toast(`Added to ${row.title}`);
    } catch (err: any) { toast(err.message); }
  }
</script>

<nav class="side glass">
  <div class="head">
    <button class="title" title={collapsed ? 'Expand Your Library (Ctrl+B)' : 'Collapse Your Library (Ctrl+B)'} onclick={() => ontoggle?.()}><Icon name="library" /> <span class="label">Your Library</span></button>
    <button class="icon-btn create" aria-label="Create playlist" title="Create playlist" onclick={createPlaylist}><Icon name="plus" /></button>
  </div>
  <div class="chips" use:glide>
    {#each ['all', 'playlists', 'albums', 'artists'] as k}
      <button class="chip" class:on={kind === k} onclick={() => (kind = k as typeof kind)}>{k[0].toUpperCase() + k.slice(1)}</button>
    {/each}
  </div>
  <input class="field filter" placeholder="Search in Your Library" bind:value={filter} />
  <div class="rows">
    {#each rows as r (r.key)}
      {@const playingHere = player.queue.contextUri === r.uri && r.uri}
      <div class="row" role="button" tabindex="0" class:active={(ui.route.name === 'playlist' || ui.route.name === 'album' || ui.route.name === 'artist') && 'id' in ui.route && ui.route.id === r.key || (ui.route.name === 'liked' && r.key === 'liked')} class:drop={dropTarget === r.key}
        title={r.title} onclick={r.open} onkeydown={(e) => e.key === 'Enter' && r.open()}
        ondragover={(e) => { e.preventDefault(); dropTarget = r.key; }} ondragleave={() => dropTarget === r.key && (dropTarget = null)} ondrop={(e) => dropOn(e, r)}>
        {#if r.key === 'liked'}
          <div class="liked"><Icon name="heart" size={18} fill /></div>
        {:else}
          <img src={thumb(r.image) ?? ''} alt="" class:round={r.round} loading="lazy" decoding="async" />
        {/if}
        <div class="txt">
          <div class="t ellipsis" class:accent={playingHere}>{r.title}</div>
          <div class="s ellipsis">{r.sub}</div>
        </div>
        {#if playingHere && player.playing}<Icon name="volume" size={16} />{/if}
      </div>
    {/each}
  </div>
</nav>

<style>
  .side { display: flex; flex-direction: column; min-height: 0; padding: 8px 8px 0; overflow: hidden; container-type: inline-size; width: 100%; }
  /* Narrow (collapsed, or a small window): covers only. */
  @container (max-width: 130px) {
    .head { flex-direction: column; gap: 6px; padding: 6px 0; }
    .label, .chips, .filter, .txt, .row > :global(svg) { display: none; }
    .row { justify-content: center; padding: 6px; }
  }
  .head { display: flex; justify-content: space-between; align-items: center; padding: 6px 8px; }
  .title { display: flex; align-items: center; gap: 10px; font-weight: 700; font-size: 15px; color: var(--text-dim); }
  .title:hover { color: var(--text); }
  .chips { display: flex; gap: 2px; margin: 6px 8px 10px; overflow-x: auto; scrollbar-width: none; }
  .filter { margin: 0 8px 8px; width: auto; padding: 7px 12px; font-size: 13px; }
  .rows { overflow-y: auto; flex: 1; padding-bottom: calc(var(--under-bar, 0px) + 8px); }
  .row { display: flex; align-items: center; gap: 12px; padding: 8px; border-radius: var(--radius-sm); cursor: pointer; color: var(--accent); }
  .row:hover { background: var(--surface-hover); }
  .row.active { background: var(--surface-active); }
  .row.drop { box-shadow: inset 0 0 0 2px var(--accent); }
  .row img, .liked { width: 48px; height: 48px; border-radius: 6px; object-fit: cover; background: var(--surface-active); flex: none; }
  .row img.round { border-radius: 50%; }
  .liked { display: grid; place-items: center; background: linear-gradient(135deg, #4a2be0, #9fd7c8); color: #fff; }
  :root[data-layout='glass'] .liked { background: linear-gradient(135deg, var(--accent), #ff9f5a); }
  .txt { min-width: 0; flex: 1; }
  .t { color: var(--text); font-size: 15px; }
  .t.accent { color: var(--accent); }
  .s { color: var(--text-dim); font-size: 13px; margin-top: 2px; }
</style>
