<script lang="ts">
  import Icon from './Icon.svelte';
  import { player } from '../lib/player.svelte';
  import { ui, fmt } from '../lib/ui.svelte';
  import { toItem } from '../lib/spotify';
  import type { QueueItem } from '../lib/types';

  let { episodes, show = null, contextName, contextUri, showShow = false }: { episodes: any[]; show?: any; contextName?: string; contextUri?: string; showShow?: boolean } = $props();
  const items = $derived(episodes.map((e) => toItem({ ...e, type: 'episode' }, e.show ?? show)).filter(Boolean) as QueueItem[]);
  const plain = (html: string) => new DOMParser().parseFromString(html ?? '', 'text/html').body.textContent ?? '';
  const date = (d?: string) => (d ? new Date(d).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' }) : '');

  function play(i: number) {
    const index = items.findIndex((it) => it.uri === episodes[i].uri);
    const resume = episodes[i].resume_point;
    const at = resume && !resume.fully_played && resume.resume_position_ms > 0 ? resume.resume_position_ms : undefined;
    if (index >= 0) player.playItems(items, index, contextName, contextUri, at);
  }
  function menu(e: MouseEvent, i: number) {
    e.preventDefault();
    const item = items.find((it) => it.uri === episodes[i].uri);
    if (item) ui.menu = { x: e.clientX, y: e.clientY, items: [item] };
  }
</script>

<div class="list">
  {#each episodes as e, i (e.id ?? i)}
    {@const current = player.item?.uri === e.uri}
    {@const resume = e.resume_point}
    <article class="ep" class:current oncontextmenu={(ev) => menu(ev, i)}>
      <img src={(e.images?.[1] ?? e.images?.[0])?.url ?? ''} alt="" loading="lazy" />
      <div class="body">
        <h4 class="ellipsis" class:accent={current}>{e.name}</h4>
        {#if showShow && e.show}<button class="link dim show" onclick={() => ui.go({ name: 'show', id: e.show.id })}>{e.show.name}</button>{/if}
        <p class="desc dim">{plain(e.html_description ?? e.description)}</p>
        <div class="foot">
          <button class="play" aria-label={current && player.playing ? 'Pause' : 'Play'} onclick={() => (current ? player.toggle() : play(i))}><Icon name={current && player.playing ? 'pause' : 'play'} size={14} fill /></button>
          {#if e.explicit}<span class="e">E</span>{/if}
          <span class="dim">{date(e.release_date)} · {fmt(e.duration_ms)}</span>
          {#if resume?.fully_played}<span class="done">Played</span>
          {:else if resume?.resume_position_ms > 0}
            <span class="dim">{fmt(e.duration_ms - resume.resume_position_ms)} left</span>
            <span class="bar"><i style="width:{Math.min(100, (resume.resume_position_ms / e.duration_ms) * 100)}%"></i></span>
          {/if}
          <button class="icon-btn more" aria-label="More options" onclick={(ev) => { ev.stopPropagation(); menu(ev, i); }}><Icon name="more" size={18} /></button>
        </div>
      </div>
    </article>
  {/each}
</div>

<style>
  .list { display: flex; flex-direction: column; }
  .ep { display: flex; gap: 16px; padding: 16px 12px; border-top: 1px solid var(--border); border-radius: var(--radius-sm); }
  .ep:hover { background: var(--surface-hover); }
  .ep img { width: 112px; height: 112px; border-radius: 8px; object-fit: cover; flex: none; background: var(--surface-active); }
  .body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  h4 { margin: 0; font-size: 16px; }
  .accent { color: var(--accent); }
  .show { align-self: flex-start; font-size: 13px; }
  .desc { margin: 0; font-size: 13px; line-height: 1.5; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .foot { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 12px; font-size: 13px; margin-top: auto; }
  .foot > span { white-space: nowrap; }
  .play { flex: none; }
  .play { width: 32px; height: 32px; border-radius: 50%; display: grid; place-items: center; background: var(--text); color: var(--bg, #000); }
  :root[data-layout='glass'] .play { background: var(--accent); color: var(--accent-text); }
  .e { display: inline-grid; place-items: center; font-size: 9px; font-weight: 700; width: 15px; height: 15px; border-radius: 3px; background: var(--text-dim); color: var(--surface-strong); }
  .done { color: var(--accent); font-weight: 600; }
  .bar { width: 80px; height: 4px; border-radius: 2px; background: var(--surface-active); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--text); }
  .more { margin-left: auto; opacity: 0; }
  .ep:hover .more { opacity: 1; }
</style>
