<script lang="ts">
  import Icon from './Icon.svelte';
  import { player } from '../lib/player.svelte';
  import { ui, fmt, artistsText } from '../lib/ui.svelte';
  import { toast } from '../lib/ui.svelte';
  import { spotify } from '../lib/spotify';
  import type { ListName, QueueItem } from '../lib/types';

  let saving = $state(false);
  /** Saves Now playing + Next in queue + Next from as a new playlist (songs and episodes). */
  async function saveAsPlaylist() {
    if (!ui.me || saving) return;
    const q = player.queue;
    const items = [q.current, ...q.queue, ...q.upcoming].filter((x): x is QueueItem => !!x);
    if (!items.length) return;
    saving = true;
    try {
      const date = new Date().toLocaleDateString(undefined, { day: 'numeric', month: 'short' });
      const p = await spotify.createPlaylist(ui.me.id, `Queue · ${date}`, 'Saved from Spotidwid');
      await spotify.addToPlaylist(p.id, items.map((i) => i.uri));
      ui.playlists = [p, ...ui.playlists];
      toast(`Saved ${items.length} songs to “${p.name}”`);
    } catch (e: any) { toast(e.message ?? String(e)); }
    saving = false;
  }

  let drag = $state<{ list: ListName; index: number } | null>(null);
  let over = $state<{ list: ListName; index: number } | null>(null);

  function drop(list: ListName, index: number) {
    if (!drag) return;
    let to = index;
    if (drag.list === list && drag.index < index) to = index - 1;
    if (!(drag.list === list && drag.index === to)) player.moveInQueue(drag.list, drag.index, list, to);
    drag = over = null;
  }
  const editable = $derived(player.isLocal);
</script>

{#snippet row(item: QueueItem, list: ListName, index: number)}
  <div
    class="row"
    class:over={over?.list === list && over.index === index}
    role="listitem"
    draggable={editable}
    ondragstart={(e) => { drag = { list, index }; e.dataTransfer?.setData('text/plain', item.uri); }}
    ondragover={(e) => { if (drag) { e.preventDefault(); over = { list, index }; } }}
    ondrop={(e) => { e.preventDefault(); drop(list, index); }}
    ondragend={() => (drag = over = null)}
    ondblclick={() => editable && player.jump(list, index)}
    oncontextmenu={(e) => { e.preventDefault(); ui.menu = { x: e.clientX, y: e.clientY, items: [item] }; }}
  >
    {#if editable}<span class="grip"><Icon name="drag" size={16} /></span>{/if}
    <img src={item.image ?? ''} alt="" loading="lazy" />
    <div class="txt">
      <div class="t ellipsis">{item.name}</div>
      <div class="s ellipsis">{artistsText(item)}</div>
    </div>
    <span class="d">{fmt(item.durationMs)}</span>
    {#if editable}<button class="icon-btn rm" aria-label="Remove from queue" onclick={() => player.removeFromQueue(list, index)}><Icon name="close" size={14} /></button>{/if}
  </div>
{/snippet}

<aside class="panel glass">
  <div class="head"><h3>Queue</h3>{#if !editable}<span class="note">Reordering works when playing on this computer</span>{/if}
    {#if player.queue.current || player.queue.upcoming.length}<button class="save" disabled={saving || !ui.me} onclick={saveAsPlaylist} title="Save the whole queue as a new playlist"><Icon name="plus" size={14} />{saving ? 'Saving…' : 'Save as playlist'}</button>{/if}
  </div>
  <div class="scroll">
    {#if player.queue.current}
      <h4>Now playing</h4>
      <div class="row current">
        <img src={player.queue.current.image ?? ''} alt="" />
        <div class="txt"><div class="t ellipsis accent">{player.queue.current.name}</div><div class="s ellipsis">{artistsText(player.queue.current)}</div></div>
        <span class="d">{fmt(player.queue.current.durationMs)}</span>
      </div>
    {/if}

    {#if player.queue.queue.length}
      <div class="sub"><h4>Next in queue</h4><button class="clear" onclick={() => player.clearQueue()}>Clear queue</button></div>
      <div role="list">
        {#each player.queue.queue as item, i (item.uid ?? i)}{@render row(item, 'queue', i)}{/each}
        <div class="end" role="presentation" ondragover={(e) => { if (drag) { e.preventDefault(); over = { list: 'queue', index: player.queue.queue.length }; } }} ondrop={(e) => { e.preventDefault(); drop('queue', player.queue.queue.length); }} class:over={over?.list === 'queue' && over.index === player.queue.queue.length}></div>
      </div>
    {:else if editable && drag?.list === 'context'}
      <div class="sub"><h4>Next in queue</h4></div>
      <div class="end big" role="presentation" ondragover={(e) => { e.preventDefault(); over = { list: 'queue', index: 0 }; }} ondrop={(e) => { e.preventDefault(); drop('queue', 0); }} class:over={over?.list === 'queue'}>Drop here to play next</div>
    {/if}

    {#if player.queue.upcoming.length}
      <div class="sub"><h4>Next from: {player.queue.contextName ?? 'your list'}</h4></div>
      <div role="list">
        {#each player.queue.upcoming.slice(0, 300) as item, i (item.uid ?? i)}{@render row(item, 'context', i)}{/each}
      </div>
      {#if player.queue.upcoming.length > 300}<p class="dim more">and {player.queue.upcoming.length - 300} more</p>{/if}
    {/if}

    {#if !player.queue.current && !player.queue.upcoming.length}
      <p class="dim empty">Your queue is empty. Play something, or right-click a song and choose “Add to queue”.</p>
    {/if}
  </div>
</aside>

<style>
  .save { margin-left: auto; display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; font-weight: 600; color: var(--text-dim); padding: 5px 10px; border-radius: 999px; background: var(--surface-hover); transition: color .15s, background .15s; flex: none; }
  .save:hover:not(:disabled) { color: var(--text); background: var(--surface-active); }
  .panel { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .head { padding: 16px 16px 4px; display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; }
  .head .note { order: 3; flex-basis: 100%; }
  h3 { margin: 0; font-size: 17px; }
  .note { font-size: 11px; color: var(--text-dim); }
  .scroll { overflow-y: auto; padding: 0 8px 16px; flex: 1; }
  h4 { margin: 16px 8px 8px; font-size: 14px; }
  .sub { display: flex; justify-content: space-between; align-items: center; }
  .clear { font-size: 12px; color: var(--text-dim); margin-right: 8px; }
  .clear:hover { color: var(--text); }
  .row { display: flex; align-items: center; gap: 10px; padding: 6px 8px; border-radius: var(--radius-sm); }
  .row:hover { background: var(--surface-hover); }
  .row.over, .end.over { box-shadow: inset 0 2px 0 var(--accent); }
  .row img { width: 40px; height: 40px; border-radius: 5px; object-fit: cover; flex: none; background: var(--surface-active); }
  .grip { color: var(--text-faint); cursor: grab; display: grid; }
  .txt { flex: 1; min-width: 0; }
  .t { font-size: 14px; }
  .accent { color: var(--accent); }
  .s, .d { font-size: 12px; color: var(--text-dim); }
  .rm { width: 26px; height: 26px; opacity: 0; }
  .row:hover .rm { opacity: 1; }
  .end { height: 10px; }
  .end.big { height: 48px; display: grid; place-items: center; border: 1px dashed var(--border); border-radius: var(--radius-sm); color: var(--text-dim); font-size: 13px; margin: 0 8px; }
  .empty, .more { padding: 12px; font-size: 13px; }
</style>
