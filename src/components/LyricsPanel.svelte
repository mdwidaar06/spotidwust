<script lang="ts">
  import { player } from '../lib/player.svelte';
  import { backend } from '../lib/backend';
  import { idOf, kindOf } from '../lib/spotify';
  import { ui } from '../lib/ui.svelte';

  let { big = false }: { big?: boolean } = $props();
  type Line = { t: number | null; text: string };
  let lines = $state<Line[]>([]);
  let source = $state('');
  let loading = $state(false);
  let box: HTMLDivElement | undefined = $state();
  let lastUri = '';

  async function load() {
    const item = player.item;
    if (!item || item.uri === lastUri) return;
    lastUri = item.uri;
    loading = true;
    lines = [];
    source = '';
    const pref = ui.settings?.lyrics_source ?? 'auto';
    if (pref === 'off' || kindOf(item.uri) === 'episode') { loading = false; source = pref === 'off' ? 'off' : ''; return; }
    try {
      const raw = pref === 'lrclib' ? null : await backend.spotifyLyrics(idOf(item.uri)).catch(() => null);
      if (raw) {
        const data = JSON.parse(raw);
        const synced = data?.lyrics?.syncType === 'LINE_SYNCED';
        lines = (data?.lyrics?.lines ?? []).map((l: any) => ({ t: synced ? Number(l.startTimeMs) : null, text: l.words === '♪' ? '♪' : l.words }));
        if (lines.length) source = 'Spotify';
      }
      if (!lines.length && pref !== 'spotify') {
        const q = new URLSearchParams({ track_name: item.name, artist_name: item.artists[0]?.name ?? '', album_name: item.album?.name ?? '', duration: String(Math.round(item.durationMs / 1000)) });
        const res = await fetch(`https://lrclib.net/api/get?${q}`);
        if (res.ok) {
          const data = await res.json();
          if (data.syncedLyrics) lines = parseLrc(data.syncedLyrics);
          else if (data.plainLyrics) lines = data.plainLyrics.split('\n').map((text: string) => ({ t: null, text }));
          if (lines.length) source = 'LRCLIB';
        }
      }
    } catch {}
    if (item.uri === player.item?.uri) loading = false;
  }

  function parseLrc(text: string): Line[] {
    const out: Line[] = [];
    for (const raw of text.split('\n')) {
      const m = raw.match(/^\[(\d+):(\d+(?:\.\d+)?)\](.*)$/);
      if (m) out.push({ t: (Number(m[1]) * 60 + Number(m[2])) * 1000, text: m[3].trim() || '♪' });
    }
    return out;
  }

  $effect(() => { player.item?.uri; load(); });

  const active = $derived.by(() => {
    const p = player.positionMs + 250;
    let idx = -1;
    for (let i = 0; i < lines.length; i++) { const t = lines[i].t; if (t !== null && t <= p) idx = i; }
    return idx;
  });

  $effect(() => {
    const el = box?.querySelector<HTMLElement>(`[data-i="${active}"]`);
    el?.scrollIntoView({ block: 'center', behavior: 'smooth' });
  });
</script>

<div class="lyrics" class:big bind:this={box}>
  {#if loading}
    <p class="dim">Looking for lyrics…</p>
  {:else if !lines.length}
    <p class="dim">{source === 'off' ? 'Lyrics are turned off in Settings.' : player.item ? "No lyrics found for this song." : 'Play a song to see its lyrics.'}</p>
  {:else}
    {#each lines as line, i}
      <button data-i={i} class="line" class:on={i === active} class:past={i < active} disabled={line.t === null} onclick={() => line.t !== null && player.seek(line.t)}>{line.text}</button>
    {/each}
    <p class="src">Lyrics from {source}</p>
  {/if}
</div>

<style>
  .lyrics { overflow-y: auto; padding: 20px 18px 40vh; display: flex; flex-direction: column; gap: 14px; height: 100%; }
  .line { text-align: left; font-size: 20px; font-weight: 700; line-height: 1.3; color: var(--text-faint); transition: color .25s, transform .25s; transform-origin: left; }
  .big .line { font-size: 34px; letter-spacing: -0.01em; }
  .line.past { color: var(--text-dim); }
  .line.on { color: var(--text); transform: scale(1.02); }
  .line:disabled { cursor: default; color: var(--text); }
  .line:not(:disabled):hover { color: var(--text); }
  .src { font-size: 11px; color: var(--text-faint); }
</style>
