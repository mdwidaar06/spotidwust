<script lang="ts">
  import { liquid } from '../lib/liquid';
  import { popFrom } from '../lib/motion';
  import Icon from './Icon.svelte';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, openUrlOf, kindOf } from '../lib/spotify';
  import { writeText } from '../lib/clipboard';

  const m = $derived(ui.menu);
  let sub = $state(false);
  let el: HTMLDivElement | undefined = $state();
  let pos = $state({ x: 0, y: 0 });

  $effect(() => {
    if (!m) return;
    sub = false;
    pos = { x: m.x, y: m.y };
    requestAnimationFrame(() => {
      if (!el) return;
      const r = el.getBoundingClientRect();
      pos = { x: Math.min(m.x, window.innerWidth - r.width - 8), y: Math.min(m.y, window.innerHeight - r.height - 8) };
    });
  });

  const close = () => (ui.menu = null);
  const first = $derived(m?.items[0]);
  const episode = $derived(!!first && kindOf(first.uri) === 'episode');
  const owned = $derived(ui.playlists.filter((p) => p.owner?.id === ui.me?.id || p.collaborative));

  async function addTo(id: string, name: string) {
    if (!m) return;
    try { await spotify.addToPlaylist(id, m.items.map((i) => i.uri)); toast(`Added to ${name}`); } catch (e: any) { toast(e.message); }
    close();
  }
  async function newPlaylist() {
    if (!m || !ui.me) return;
    const items = m.items;
    try {
      const p = await spotify.createPlaylist(ui.me.id, items.length === 1 ? items[0].name : 'New Playlist');
      await spotify.addToPlaylist(p.id, items.map((i) => i.uri));
      ui.playlists = [p, ...ui.playlists];
      toast(`Added to ${p.name}`);
    } catch (e: any) { toast(e.message); }
    close();
  }
  async function removeFromPlaylist() {
    const ctx = m?.context;
    if (!m || !ctx?.playlistId) return;
    try { await spotify.removeFromPlaylist(ctx.playlistId, m.items.map((i) => i.uri)); toast('Removed from this playlist'); ctx.onRemoved?.(); } catch (e: any) { toast(e.message); }
    close();
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && close()} onblur={close} />
{#if m && first}
  <div class="scrim" role="presentation" onclick={close} oncontextmenu={(e) => { e.preventDefault(); close(); }}></div>
  <div class="menu glass frost" role="menu" use:liquid={{ depth: 26, bezel: 18 }} bind:this={el} style="left:{pos.x}px;top:{pos.y}px" use:popFrom={m ? { x: m.x, y: m.y } : null}>
    <button role="menuitem" onclick={() => { player.addToQueue(m.items); close(); }}><Icon name="queue" size={16} />Add to queue</button>
    <button role="menuitem" onclick={() => { player.addToQueue(m.items, true); close(); }}><Icon name="next" size={16} />Play next</button>
    <hr />
    <div class="has-sub" role="presentation" onmouseenter={() => (sub = true)} onmouseleave={() => (sub = false)}>
      <button role="menuitem" onclick={() => (sub = !sub)}><Icon name="plus" size={16} />Add to playlist<span class="chev">›</span></button>
      {#if sub}
        <div class="submenu glass frost pop-in" style="transform-origin: left top">
          <button onclick={newPlaylist}><Icon name="plus" size={16} />New playlist</button>
          <hr />
          {#each owned as p (p.id)}<button class="ellipsis" onclick={() => addTo(p.id, p.name)}>{p.name}</button>{/each}
        </div>
      {/if}
    </div>
    {#if m.context?.owned && m.context.playlistId}
      <button role="menuitem" onclick={removeFromPlaylist}><Icon name="trash" size={16} />Remove from this playlist</button>
    {/if}
    <button role="menuitem" onclick={() => { player.toggleLike(first); close(); }}><Icon name="heart" size={16} />{episode ? 'Save to / remove from Your Episodes' : 'Save to / remove from Liked Songs'}</button>
    <hr />
    {#if first.show}<button role="menuitem" onclick={() => { ui.go({ name: 'show', id: first.show!.id }); close(); }}><Icon name="album" size={16} />Go to podcast</button>{/if}
    {#if first.artists.length > 1}
      {#each first.artists as a}<button role="menuitem" onclick={() => { ui.go({ name: 'artist', id: a.id }); close(); }}><Icon name="user" size={16} /><span class="ellipsis">Go to {a.name}</span></button>{/each}
    {:else if first.artists[0]}<button role="menuitem" onclick={() => { ui.go({ name: 'artist', id: first.artists[0].id }); close(); }}><Icon name="user" size={16} />Go to artist</button>{/if}
    {#if first.album}<button role="menuitem" onclick={() => { ui.go({ name: 'album', id: first.album!.id }); close(); }}><Icon name="album" size={16} />Go to album</button>{/if}
    <hr />
    <button role="menuitem" onclick={() => { writeText(m.items.map((i) => openUrlOf(i.uri)).join('\n')); toast(m.items.length > 1 ? 'Links copied' : 'Link copied'); close(); }}><Icon name="link" size={16} />{episode ? 'Copy episode link' : 'Copy song link'}</button>
    <button role="menuitem" onclick={() => { writeText(`${first.name} - ${first.artists.length ? first.artists.map((a) => a.name).join(', ') : first.show?.name ?? ''}`); toast('Copied'); close(); }}><Icon name="music" size={16} />Copy title and artists</button>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 90; }
  .menu, .submenu { position: fixed; z-index: 91; min-width: 240px; padding: 6px; background: var(--surface-strong); border-radius: var(--radius-sm); }
  :root[data-layout='classic'] .menu, :root[data-layout='classic'] .submenu { background: #282828; box-shadow: var(--shadow); }
  button { display: flex; align-items: center; gap: 12px; width: 100%; padding: 9px 12px; border-radius: 6px; font-size: 14px; text-align: left; color: var(--text); }
  button:hover { background: var(--surface-hover); }
  :root[data-layout='classic'] button:hover { background: #3e3e3e; }
  hr { border: 0; border-top: 1px solid var(--border); margin: 4px 0; }
  .has-sub { position: relative; }
  .chev { margin-left: auto; }
  .submenu { position: absolute; left: 100%; top: -6px; max-height: 360px; overflow-y: auto; }
</style>
