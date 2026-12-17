<script lang="ts">
  import { thumb } from '../lib/spotify';
  import { stagger } from '../lib/motion';
  import Icon from './Icon.svelte';
  import { player } from '../lib/player.svelte';
  import { ui, fmt } from '../lib/ui.svelte';
  import type { QueueItem } from '../lib/types';

  let {
    tracks,
    contextName,
    contextUri,
    showAlbum = true,
    showCover = true,
    numbered = true,
    playlistId,
    owned = false,
    snapshot,
    addedAt,
    onReorder,
    onRemoved,
  }: {
    tracks: QueueItem[];
    contextName?: string;
    contextUri?: string;
    showAlbum?: boolean;
    showCover?: boolean;
    numbered?: boolean;
    playlistId?: string;
    owned?: boolean;
    snapshot?: string;
    addedAt?: (string | null)[];
    onReorder?: (from: number, to: number) => void;
    onRemoved?: () => void;
  } = $props();

  let selected = $state<number | null>(null);
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);

  function play(i: number) {
    player.playItems(tracks, i, contextName, contextUri);
  }

  function menu(e: MouseEvent, i: number) {
    e.preventDefault();
    selected = i;
    ui.menu = { x: e.clientX, y: e.clientY, items: [tracks[i]], context: { playlistId, owned, index: i, snapshot, onRemoved } };
  }

  function key(e: KeyboardEvent, i: number) {
    if (e.key === 'Enter') play(i);
    else if (e.key === 'ArrowDown') { (e.currentTarget as HTMLElement).nextElementSibling instanceof HTMLElement && ((e.currentTarget as HTMLElement).nextElementSibling as HTMLElement).focus(); e.preventDefault(); }
    else if (e.key === 'ArrowUp') { (e.currentTarget as HTMLElement).previousElementSibling instanceof HTMLElement && ((e.currentTarget as HTMLElement).previousElementSibling as HTMLElement).focus(); e.preventDefault(); }
  }

  const added = (iso: string | null | undefined) => {
    if (!iso) return '';
    const d = new Date(iso);
    const days = (Date.now() - d.getTime()) / 86400000;
    if (days < 1) return 'Today';
    if (days < 30) return `${Math.floor(days)} day${days >= 2 ? 's' : ''} ago`;
    return d.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
  };

  const reorderable = $derived(owned && !!onReorder);
</script>

<div class="list" role="grid" aria-rowcount={tracks.length} use:stagger={{ selector: '.row:not(.head)', max: 18, step: 22 }}>
  <div class="row head" class:no-album={!showAlbum} class:with-added={!!addedAt}>
    <span class="num">#</span>
    <span>Title</span>
    {#if showAlbum}<span>Album</span>{/if}
    {#if addedAt}<span>Date added</span>{/if}
    <span class="dur"><Icon name="clock" size={16} /></span>
  </div>
  {#each tracks as t, i (i + t.uri)}
    {@const current = player.item?.uri === t.uri}
    <div
      class="row cv-row"
      class:no-album={!showAlbum}
      class:with-added={!!addedAt}
      class:current
      class:selected={selected === i}
      class:drop={dragOver === i && dragFrom !== null && dragFrom !== i}
      role="row"
      tabindex="0"
      draggable={reorderable}
      onclick={() => (selected = i)}
      ondblclick={() => play(i)}
      oncontextmenu={(e) => menu(e, i)}
      onkeydown={(e) => key(e, i)}
      ondragstart={(e) => { dragFrom = i; e.dataTransfer?.setData('text/plain', t.uri); }}
      ondragover={(e) => { if (dragFrom !== null) { e.preventDefault(); dragOver = i; } }}
      ondragleave={() => dragOver === i && (dragOver = null)}
      ondrop={(e) => { e.preventDefault(); if (dragFrom !== null && dragFrom !== i) onReorder?.(dragFrom, i); dragFrom = dragOver = null; }}
      ondragend={() => (dragFrom = dragOver = null)}
    >
      <span class="num">
        <span class="n">{#if current && player.playing}<span class="eq"><i></i><i></i><i></i></span>{:else if numbered}{i + 1}{:else}<Icon name="music" size={14} />{/if}</span>
        <button class="p" aria-label="Play {t.name}" onclick={() => (current ? player.toggle() : play(i))}><Icon name={current && player.playing ? 'pause' : 'play'} size={14} fill /></button>
      </span>
      <span class="title">
        {#if showCover}<img src={thumb(t.image) ?? ''} alt="" loading="lazy" decoding="async" class:empty={!t.image} />{/if}
        <span class="ellipsis">
          <span class="name ellipsis" class:accent={current}>{t.name}</span>
          <span class="sub ellipsis">
            {#if t.explicit}<span class="e">E</span>{/if}
            {#if t.show}<button class="link" onclick={(e) => { e.stopPropagation(); ui.go({ name: 'show', id: t.show!.id }); }}>{t.show.name}</button>{/if}
            {#each t.artists as a, ai}<button class="link" onclick={(e) => { e.stopPropagation(); ui.go({ name: 'artist', id: a.id }); }}>{a.name}</button>{ai < t.artists.length - 1 ? ', ' : ''}{/each}
          </span>
        </span>
      </span>
      {#if showAlbum}
        <span class="album ellipsis">{#if t.album}<button class="link" onclick={(e) => { e.stopPropagation(); ui.go({ name: 'album', id: t.album!.id }); }}>{t.album.name}</button>{/if}</span>
      {/if}
      {#if addedAt}<span class="added dim">{added(addedAt[i])}</span>{/if}
      <span class="dur dim">
        <button class="more" aria-label="More options" onclick={(e) => { e.stopPropagation(); menu(e, i); }}><Icon name="more" size={18} /></button>
        {fmt(t.durationMs)}
      </span>
    </div>
  {/each}
</div>

<style>
  .list { display: flex; flex-direction: column; }
  .row {
    display: grid; grid-template-columns: 40px minmax(200px, 4fr) minmax(120px, 3fr) 90px;
    align-items: center; gap: 14px; height: var(--row-h); padding: 0 14px;
    border-radius: var(--radius-sm); color: var(--text-dim);
    content-visibility: auto; contain-intrinsic-size: auto var(--row-h);
  }
  .row.with-added { grid-template-columns: 40px minmax(200px, 4fr) minmax(120px, 3fr) 130px 90px; }
  .row.no-album { grid-template-columns: 40px minmax(200px, 1fr) 90px; }
  .row.no-album.with-added { grid-template-columns: 40px minmax(200px, 1fr) 130px 90px; }
  .row.head { height: 36px; font-size: 12px; letter-spacing: 0.04em; text-transform: uppercase; border-bottom: 1px solid var(--border); border-radius: 0; margin-bottom: 8px; position: sticky; top: 0; z-index: 1; background: transparent; backdrop-filter: var(--blur); }
  :root[data-layout='classic'] .row.head { background: var(--surface); text-transform: none; font-size: 13px; letter-spacing: 0; }
  .row:not(.head):hover, .row:focus-visible { background: var(--surface-hover); outline: none; }
  .row.selected { background: var(--surface-active); }
  .row.drop { box-shadow: inset 0 2px 0 var(--accent); }
  .num { position: relative; text-align: right; font-variant-numeric: tabular-nums; display: grid; justify-items: end; }
  .num .p { display: none; color: var(--text); }
  .row:hover .num .n, .row:focus-visible .num .n { display: none; }
  .row:hover .num .p, .row:focus-visible .num .p { display: block; }
  .title { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .title img { width: 40px; height: 40px; border-radius: 6px; object-fit: cover; background: var(--surface-active); flex: none; }
  .title > span { display: flex; flex-direction: column; min-width: 0; }
  .name { color: var(--text); font-size: 15px; }
  .name.accent, .current .num { color: var(--accent); }
  .sub { font-size: 13px; }
  .e { display: inline-grid; place-items: center; font-size: 9px; font-weight: 700; width: 15px; height: 15px; border-radius: 3px; background: var(--text-dim); color: var(--surface-strong); margin-right: 6px; vertical-align: 1px; }
  .album { font-size: 14px; }
  .dur { display: flex; justify-content: flex-end; align-items: center; gap: 10px; font-variant-numeric: tabular-nums; }
  .more { opacity: 0; color: var(--text-dim); display: grid; }
  .row:hover .more { opacity: 1; }
  .eq { display: inline-flex; gap: 2px; align-items: flex-end; height: 14px; }
  .eq i { width: 3px; height: 14px; background: var(--accent); animation: eq 0.9s ease-in-out infinite; border-radius: 1px; transform-origin: bottom; will-change: transform; }
  .eq i:nth-child(2) { animation-delay: -0.3s; }
  .eq i:nth-child(3) { animation-delay: -0.6s; }
  /* transform, not height: runs on the compositor without repainting. */
  @keyframes eq { 0%, 100% { transform: scaleY(.3); } 50% { transform: scaleY(1); } }
</style>
