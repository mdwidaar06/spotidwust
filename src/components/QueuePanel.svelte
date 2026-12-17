<script lang="ts">
  import { thumb } from '../lib/spotify';
  import ProgressButton from './ProgressButton.svelte';
  import Icon from './Icon.svelte';
  import { player } from '../lib/player.svelte';
  import { ui, fmt, artistsText } from '../lib/ui.svelte';
  import { toast } from '../lib/ui.svelte';
  import { spotify } from '../lib/spotify';
  import type { ListName, QueueItem } from '../lib/types';

  /** Saves Now playing + Next in queue + Next from as a new playlist (songs and episodes). */
  async function saveAsPlaylist() {
    if (!ui.me) return;
    const q = player.queue;
    const items = [q.current, ...q.queue, ...q.upcoming].filter((x): x is QueueItem => !!x);
    if (!items.length) return;
    try {
      const date = new Date().toLocaleDateString(undefined, { day: 'numeric', month: 'short' });
      const p = await spotify.createPlaylist(ui.me.id, `Queue · ${date}`, 'Saved from Spotidwid');
      await spotify.addToPlaylist(p.id, items.map((i) => i.uri));
      ui.playlists = [p, ...ui.playlists];
      toast(`Saved ${items.length} songs to “${p.name}”`);
    } catch (e: any) { toast(e.message ?? String(e)); throw e; }
  }

  // ── Drag to reorder (pointer events, so it works inside the Tauri window) ──
  // Grab a row anywhere and move it; the other rows slide out of the way, the
  // row you hold tilts with its speed, and it drops into place when you let go.
  type Pos = { list: ListName; index: number };
  let scroller: HTMLDivElement;
  let drag = $state<{ from: Pos; dy: number; tilt: number; h: number } | null>(null);
  let target = $state<Pos | null>(null);
  let settling = $state(false);
  let pending: { from: Pos; y: number; id: number; el: HTMLElement } | null = null;
  let rects: Record<ListName, { mid: number }[]> = { queue: [], context: [] };
  let contextTop = Infinity;
  let startY = 0, startScroll = 0, lastY = 0, lastT = 0, vy = 0, pointerY = 0, autoRaf = 0;
  const editable = $derived(player.isLocal);

  function measure() {
    for (const list of ['queue', 'context'] as ListName[]) {
      rects[list] = Array.from(scroller.querySelectorAll<HTMLElement>(`[data-list="${list}"]`)).map((el) => {
        const r = el.getBoundingClientRect();
        return { mid: r.top + r.height / 2 + scroller.scrollTop };
      });
    }
    const ctx = scroller.querySelector<HTMLElement>('[data-section="context"]');
    contextTop = ctx ? ctx.getBoundingClientRect().top + scroller.scrollTop : Infinity;
  }

  function down(e: PointerEvent, list: ListName, index: number) {
    if (!editable || e.button !== 0 || (e.target as HTMLElement).closest('button')) return;
    pending = { from: { list, index }, y: e.clientY, id: e.pointerId, el: e.currentTarget as HTMLElement };
  }
  function move(e: PointerEvent) {
    pointerY = e.clientY;
    if (pending && !drag && Math.abs(e.clientY - pending.y) > 4) {
      pending.el.setPointerCapture(pending.id);
      measure();
      startY = pending.y; startScroll = scroller.scrollTop; lastY = e.clientY; lastT = performance.now();
      drag = { from: pending.from, dy: 0, tilt: 0, h: pending.el.getBoundingClientRect().height };
      target = pending.from;
      autoScroll();
    }
    if (!drag) return;
    const now = performance.now();
    vy = vy * 0.6 + ((e.clientY - lastY) / Math.max(8, now - lastT)) * 0.4;
    lastY = e.clientY; lastT = now;
    update();
  }
  function update() {
    if (!drag) return;
    const y = pointerY + scroller.scrollTop;
    drag.dy = pointerY - startY + (scroller.scrollTop - startScroll);
    drag.tilt = Math.max(-5, Math.min(5, vy * 5));
    const list: ListName = y > contextTop && rects.context.length ? 'context' : 'queue';
    let index = 0;
    rects[list].forEach((r, i) => { if (!(drag!.from.list === list && drag!.from.index === i) && r.mid < y) index++; });
    target = { list, index };
  }
  function up() {
    pending = null;
    cancelAnimationFrame(autoRaf);
    if (!drag || !target) { drag = null; return; }
    const { from } = drag, to = target;
    // Drop without a jump: freeze transitions while the list re-renders in its new order.
    settling = true;
    drag = null; target = null;
    if (from.list !== to.list || from.index !== to.index) player.moveInQueue(from.list, from.index, to.list, to.index);
    setTimeout(() => (settling = false), 120);
  }
  /** Scrolls when you hold a row near the top or bottom edge. */
  function autoScroll() {
    const r = scroller.getBoundingClientRect();
    const edge = 48;
    const d = pointerY < r.top + edge ? -(r.top + edge - pointerY) : pointerY > r.bottom - edge ? pointerY - (r.bottom - edge) : 0;
    if (d) { scroller.scrollTop += d * 0.25; update(); }
    if (drag) autoRaf = requestAnimationFrame(autoScroll);
  }
  /** How far a resting row moves to open a gap for the one being dragged. */
  function shift(list: ListName, i: number): number {
    if (!drag || !target) return 0;
    const { from, h } = drag, to = target;
    if (from.list === list && from.index === i) return 0;
    if (from.list === to.list) {
      if (list !== from.list) return 0;
      if (from.index < to.index && i > from.index && i <= to.index) return -h;
      if (from.index > to.index && i >= to.index && i < from.index) return h;
      return 0;
    }
    if (list === from.list && i > from.index) return -h;
    if (list === to.list && i >= to.index) return h;
    return 0;
  }
</script>

<svelte:window onpointermove={move} onpointerup={up} onpointercancel={up} />

{#snippet row(item: QueueItem, list: ListName, index: number)}
  {@const lifted = drag?.from.list === list && drag.from.index === index}
  <div
    class="row"
    class:editable
    class:lifted
    data-list={list}
    role="listitem"
    style={lifted && drag ? `transform: translateY(${drag.dy}px) rotate(${drag.tilt}deg) scale(1.03)` : `transform: translateY(${shift(list, index)}px)`}
    onpointerdown={(e) => down(e, list, index)}
    ondblclick={() => editable && player.jump(list, index)}
    oncontextmenu={(e) => { e.preventDefault(); ui.menu = { x: e.clientX, y: e.clientY, items: [item] }; }}
  >
    {#if editable}<span class="grip" aria-hidden="true"><Icon name="drag" size={16} /></span>{/if}
    {#if item.image}<img src={thumb(item.image)} alt="" loading="lazy" decoding="async" draggable="false" />{:else}<span class="noart"><Icon name="music" size={16} /></span>{/if}
    <div class="txt">
      <div class="t ellipsis">{item.name}</div>
      <div class="s ellipsis">{artistsText(item)}</div>
    </div>
    <span class="d">{fmt(item.durationMs)}</span>
    {#if editable}<button class="icon-btn rm" aria-label="Remove from queue" onclick={() => player.removeFromQueue(list, index)}><Icon name="close" size={14} /></button>{/if}
  </div>
{/snippet}

<aside class="panel glass" class:dragging={!!drag} class:settling>
  <div class="head"><h3>Queue</h3>{#if !editable}<span class="note">Reordering works when playing on this computer</span>{/if}
    {#if player.queue.current || player.queue.upcoming.length}<ProgressButton class="save" disabled={!ui.me} run={saveAsPlaylist} title="Save the whole queue as a new playlist"><Icon name="plus" size={14} />Save as playlist</ProgressButton>{/if}
  </div>
  <div class="scroll" bind:this={scroller}>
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
      </div>
    {:else if editable && drag?.from.list === 'context'}
      <div class="sub"><h4>Next in queue</h4></div>
      <div class="end big" class:over={target?.list === 'queue'}>Drop here to play next</div>
    {/if}

    {#if player.queue.upcoming.length}
      <div class="sub" data-section="context"><h4>Next from: {player.queue.contextName ?? 'your list'}</h4></div>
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
  :global(.save) { margin-left: auto; display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; font-weight: 600; color: var(--text-dim); padding: 5px 10px; border-radius: 999px; background: var(--surface-hover); transition: color .15s, background .15s; flex: none; }
  :global(.save:hover:not(:disabled)) { color: var(--text); background: var(--surface-active); }
  .panel { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .head { padding: 16px 16px 4px; display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; }
  .head .note { order: 3; flex-basis: 100%; }
  h3 { margin: 0; font-size: 17px; }
  .note { font-size: 11px; color: var(--text-dim); }
  .scroll { overflow-y: auto; padding: 0 8px calc(var(--under-bar, 0px) + 16px); flex: 1; }
  h4 { margin: 16px 8px 8px; font-size: 14px; }
  .sub { display: flex; justify-content: space-between; align-items: center; }
  .clear { font-size: 12px; color: var(--text-dim); margin-right: 8px; }
  .clear:hover { color: var(--text); }
  .row { position: relative; display: flex; align-items: center; gap: 10px; padding: 6px 8px; border-radius: var(--radius-sm); transition: transform var(--dur-3) var(--ease-spring), background var(--dur-1), box-shadow var(--dur-2); touch-action: none; }
  .row:hover { background: var(--surface-hover); }
  .row.editable { cursor: grab; }
  .dragging .row { cursor: grabbing; }
  .dragging .row:not(.lifted):hover { background: none; }
  .row.lifted { z-index: 5; transition: box-shadow var(--dur-2), background var(--dur-2); background: var(--surface-strong); box-shadow: 0 14px 34px rgba(0,0,0,.4), 0 0 0 1px var(--border); backdrop-filter: blur(20px); }
  .settling .row { transition: none; }
  .end.over { border-color: var(--accent); color: var(--text); background: color-mix(in srgb, var(--accent) 12%, transparent); }
  .row img, .noart { width: 40px; height: 40px; border-radius: 5px; object-fit: cover; flex: none; background: var(--surface-active); }
  .noart { display: grid; place-items: center; color: var(--text-faint); }
  /* Grip: faint at rest, clear on hover, accent while held. */
  .grip { display: grid; place-items: center; width: 14px; margin: 0 -4px 0 -2px; color: var(--text-dim); opacity: .35; transition: opacity var(--dur-2), color var(--dur-2); }
  .row:hover .grip { opacity: .9; }
  .row.lifted .grip { opacity: 1; color: var(--accent); }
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
