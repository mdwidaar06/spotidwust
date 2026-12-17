<script lang="ts">
  // Classic 275×116 mini player. With a skin it is drawn from the skin's
  // sprite sheets; with no skin it uses Spotidwid's own built-in look.
  import { player } from '../lib/player.svelte';
  import { fmt, artistsText } from '../lib/ui.svelte';
  import type { Skin } from './wsz';
  import type { QueueItem, ListName } from '../lib/types';

  let {
    skin = null,
    scale = 2,
    onEject,
    onClose,
    onMinimize,
    onSize,
    showPlaylist = true,
  }: {
    skin: Skin | null;
    scale?: number;
    onEject?: () => void;
    onClose?: () => void;
    onMinimize?: () => void;
    /** Exact pixel size of everything shown (main window + playlist), so the OS window can match it. */
    onSize?: (w: number, h: number) => void;
    showPlaylist?: boolean;
  } = $props();

  const W = 275;
  const H = 116;
  const PL_H = 116;
  const s = $derived(Math.max(1, Math.round(scale || 1)));

  // ---------------------------------------------------------------- state
  let pressed = $state<string | null>(null);
  let focused = $state(true);
  let shaded = $state(false);
  let plOverride = $state<boolean | null>(null);
  const plOpen = $derived(plOverride ?? showPlaylist);
  let remaining = $state(false);
  let stopped = $state(false);
  let vizMode = $state<'spectrum' | 'scope' | 'off'>('spectrum');
  let posDrag = $state<number | null>(null); // 0..1 while dragging the position thumb
  let volDrag = $state<number | null>(null);
  let selected = $state<number | null>(null);
  let marqueeOffset = $state(0);
  let root: HTMLDivElement;
  let vis = $state<HTMLCanvasElement | null>(null);

  $effect(() => {
    if (player.playing) stopped = false;
  });

  const item = $derived(player.item);
  const duration = $derived(player.durationMs || 0);
  const volume = $derived(volDrag ?? player.state.volume ?? 0);
  const repeatOn = $derived(player.state.repeat !== 'off');
  const shuffleOn = $derived(!!player.state.shuffle);
  const hasText = $derived(!!skin?.images.text);
  const numKey = $derived(skin?.images.nums_ex ? 'nums_ex' : 'numbers');

  // ---------------------------------------------------------------- sprite helpers
  const at = (x: number, y: number, w: number, h: number) => `left:${x}px;top:${y}px;width:${w}px;height:${h}px;`;

  /** Destination box plus (when a skin is loaded) the sprite's background. */
  function sp(key: string, sx: number, sy: number, w: number, h: number, dx: number, dy: number): string {
    let st = at(dx, dy, w, h);
    const url = skin?.images[key];
    if (url) st += `background-image:url("${url}");background-position:-${sx}px -${sy}px;`;
    return st;
  }

  // ---------------------------------------------------------------- text.bmp glyphs
  const ROW0 = 'abcdefghijklmnopqrstuvwxyz"@';
  const ROW1 = "0123456789…:()-'!_+\\/[]^&%.=$#";
  const ROW2 = 'ÅÖÄ?*';
  const ALIAS: Record<string, string> = { '<': '(', '>': ')', '{': '(', '}': ')', ',': '.', ';': ':', '`': "'", '’': "'", '‘': "'", '"': '"', '“': '"', '”': '"', '~': '-', '–': '-', '—': '-', '|': '!', '*': '*' };

  function glyph(ch: string): [number, number] {
    const up = ch.toUpperCase();
    const r2 = ROW2.indexOf(up);
    if (r2 >= 0) return [r2 * 5, 12];
    let c = ALIAS[ch] ?? ch;
    const lower = c.toLowerCase();
    let i = ROW0.indexOf(lower);
    if (i < 0 && lower.length === 1) {
      const plain = lower.normalize('NFD').replace(/[\u0300-\u036f]/g, '');
      i = ROW0.indexOf(plain);
    }
    if (i >= 0) return [i * 5, 0];
    const j = ROW1.indexOf(c);
    if (j >= 0) return [j * 5, 6];
    return [150, 0]; // space
  }

  function textSprites(str: string, x: number, y: number) {
    return Array.from(str).map((ch, i) => {
      const [gx, gy] = glyph(ch);
      return sp('text', gx, gy, 5, 6, x + i * 5, y);
    });
  }

  // ---------------------------------------------------------------- marquee
  const title = $derived(item ? `${artistsText(item)} - ${item.name} (${fmt(duration)})` : 'Spotidwid');
  const cols = $derived(skin && hasText ? 31 : 36);
  const scrolling = $derived(Array.from(title).length > cols);
  const loopText = $derived(Array.from(title + '  ***  '));
  const marquee = $derived.by(() => {
    if (!scrolling) return title;
    const chars = loopText;
    let out = '';
    for (let i = 0; i < cols; i++) out += chars[(marqueeOffset + i) % chars.length];
    return out;
  });

  $effect(() => {
    void title;
    marqueeOffset = 0;
  });
  $effect(() => {
    if (!scrolling) return;
    const id = setInterval(() => (marqueeOffset = (marqueeOffset + 1) % loopText.length), 200);
    return () => clearInterval(id);
  });

  // ---------------------------------------------------------------- time display
  const showTime = $derived(!!item && !stopped);
  const timeDigits = $derived.by(() => {
    const pos = posDrag !== null ? posDrag * duration : player.positionMs;
    const ms = remaining ? Math.max(0, duration - pos) : pos;
    const sec = Math.floor(ms / 1000);
    const m = Math.floor(sec / 60) % 100;
    const ss = sec % 60;
    return [Math.floor(m / 10), m % 10, Math.floor(ss / 10), ss % 10];
  });
  const DIGIT_X = [48, 60, 78, 90];

  // ---------------------------------------------------------------- kbps / kHz
  const kbps = $derived(item && player.state.bitrate ? String(player.state.bitrate).slice(-3).padStart(3, ' ') : '');
  const khz = $derived(item ? '44' : '');

  // ---------------------------------------------------------------- transport
  const playState = $derived(player.playing ? 'play' : !item || stopped ? 'stop' : 'pause');

  function doPrev() {
    player.previous();
  }
  function doPlay() {
    stopped = false;
    if (!player.playing) player.play();
    else player.seek(0);
  }
  function doPause() {
    if (player.playing) player.pause();
    else if (item && !stopped) player.play();
  }
  function doStop() {
    stopped = true;
    if (player.playing) player.pause();
    player.seek(0);
  }
  function doNext() {
    player.next();
  }

  // ---------------------------------------------------------------- sliders
  function localX(e: PointerEvent, el: HTMLElement, width: number) {
    const r = el.getBoundingClientRect();
    const k = r.width / width || 1;
    return (e.clientX - r.left) / k;
  }

  const posFrac = $derived(posDrag ?? (duration ? Math.min(1, Math.max(0, player.positionMs / duration)) : 0));

  function posFromEvent(e: PointerEvent) {
    const x = localX(e, e.currentTarget as HTMLElement, 248);
    return Math.max(0, Math.min(1, (x - 14.5) / (248 - 29)));
  }
  function posDown(e: PointerEvent) {
    if (e.button !== 0 || !duration) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    posDrag = posFromEvent(e);
  }
  function posMove(e: PointerEvent) {
    if (posDrag !== null) posDrag = posFromEvent(e);
  }
  function posUp(e: PointerEvent) {
    if (posDrag === null) return;
    const f = posFromEvent(e);
    posDrag = null;
    player.seek(Math.round(f * duration));
  }

  let volSent = 0;
  function volFromEvent(e: PointerEvent) {
    const x = localX(e, e.currentTarget as HTMLElement, 68);
    return Math.max(0, Math.min(1, (x - 7) / (68 - 14)));
  }
  function volDown(e: PointerEvent) {
    if (e.button !== 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    volDrag = volFromEvent(e);
  }
  function volMove(e: PointerEvent) {
    if (volDrag === null) return;
    volDrag = volFromEvent(e);
    const now = performance.now();
    if (now - volSent > 50) {
      volSent = now;
      player.setVolume(volDrag);
    }
  }
  function volUp(e: PointerEvent) {
    if (volDrag === null) return;
    const v = volFromEvent(e);
    volDrag = null;
    player.setVolume(v);
  }
  function volWheel(e: WheelEvent) {
    e.preventDefault();
    player.setVolume((player.state.volume ?? 0) + (e.deltaY < 0 ? 0.05 : -0.05));
  }

  // ---------------------------------------------------------------- keyboard
  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key.toLowerCase();
    const map: Record<string, () => void> = {
      z: doPrev,
      x: doPlay,
      c: doPause,
      v: doStop,
      b: doNext,
      arrowleft: () => player.seekBy(-5000),
      arrowright: () => player.seekBy(5000),
      arrowup: () => player.setVolume((player.state.volume ?? 0) + 0.05),
      arrowdown: () => player.setVolume((player.state.volume ?? 0) - 0.05),
    };
    const fn = map[k];
    if (!fn) return;
    e.preventDefault();
    fn();
  }

  // ---------------------------------------------------------------- visualizer
  function parseColour(c: string): [number, number, number] | null {
    c = c.trim();
    let m = c.match(/^#([0-9a-f]{3})$/i);
    if (m) return [0, 1, 2].map((i) => parseInt(m![1][i] + m![1][i], 16)) as [number, number, number];
    m = c.match(/^#([0-9a-f]{6})/i);
    if (m) return [0, 2, 4].map((i) => parseInt(m![1].slice(i, i + 2), 16)) as [number, number, number];
    m = c.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/i);
    if (m) return [+m[1], +m[2], +m[3]];
    return null;
  }

  /** Built-in palette: shades of the accent colour on a transparent LCD. */
  function builtinPalette(): string[] {
    const accent = parseColour(getComputedStyle(root).getPropertyValue('--accent')) ?? [77, 255, 160];
    const shade = (k: number, a = 1) => `rgba(${accent.map((v) => Math.round(Math.min(255, v * k))).join(',')},${a})`;
    const out: string[] = ['rgba(0,0,0,0)', shade(0.35, 0.35)];
    for (let i = 0; i < 16; i++) out.push(shade(1.25 - (i / 15) * 0.7));
    for (let i = 0; i < 5; i++) out.push(shade(1.2 - i * 0.15));
    out.push('rgba(255,255,255,0.9)');
    return out;
  }

  const BARS = 19;
  let levels = new Array<number>(BARS).fill(0);
  let peaks = new Array<number>(BARS).fill(0);
  let peakVel = new Array<number>(BARS).fill(0);

  function bandsTo(src: number[], n: number) {
    const out = new Array<number>(n).fill(0);
    if (!src.length) return out;
    for (let i = 0; i < n; i++) {
      const a = Math.floor((i * src.length) / n);
      const b = Math.max(a + 1, Math.floor(((i + 1) * src.length) / n));
      let m = 0;
      for (let k = a; k < b; k++) m = Math.max(m, src[k] ?? 0);
      out[i] = m;
    }
    return out;
  }

  function paintBackground(ctx: CanvasRenderingContext2D, pal: string[]) {
    ctx.clearRect(0, 0, 76, 16);
    ctx.fillStyle = pal[0];
    ctx.fillRect(0, 0, 76, 16);
    ctx.fillStyle = pal[1];
    for (let y = 1; y < 16; y += 2) for (let x = 0; x < 76; x += 2) ctx.fillRect(x, y, 1, 1);
  }

  function drawVis(pal: string[]) {
    const ctx = vis?.getContext('2d');
    if (!ctx) return;
    paintBackground(ctx, pal);
    const f = player.viz;
    if (!f) return;
    if (vizMode === 'spectrum') {
      const target = bandsTo(f.spectrum, BARS);
      for (let i = 0; i < BARS; i++) {
        const t = Math.max(0, Math.min(1, target[i]));
        levels[i] = t > levels[i] ? t : Math.max(t, levels[i] - 0.05);
        if (levels[i] >= peaks[i]) {
          peaks[i] = levels[i];
          peakVel[i] = 0;
        } else {
          peakVel[i] += 0.002;
          peaks[i] = Math.max(levels[i], peaks[i] - peakVel[i]);
        }
        const hgt = Math.round(levels[i] * 16);
        const x = i * 4;
        for (let row = 16 - hgt; row < 16; row++) {
          ctx.fillStyle = pal[2 + row];
          ctx.fillRect(x, row, 3, 1);
        }
        if (peaks[i] > 0.02) {
          const py = Math.max(0, Math.min(15, 16 - Math.round(peaks[i] * 16) - 1));
          ctx.fillStyle = pal[23];
          ctx.fillRect(x, py, 3, 1);
        }
      }
    } else if (vizMode === 'scope') {
      const sc = f.scope;
      let prev = 8;
      for (let x = 0; x < 76; x++) {
        const v = sc.length ? sc[Math.floor((x * sc.length) / 76)] ?? 0 : 0;
        const y = Math.max(0, Math.min(15, Math.round(8 - v * 8)));
        const top = x === 0 ? y : Math.min(prev, y);
        const bottom = x === 0 ? y : Math.max(prev, y);
        for (let yy = top; yy <= bottom; yy++) {
          ctx.fillStyle = pal[18 + Math.min(4, Math.floor(Math.abs(yy - 8) / 2))];
          ctx.fillRect(x, yy, 1, 1);
        }
        prev = y;
      }
    }
  }

  $effect(() => {
    const mode = vizMode;
    const run = player.playing && mode !== 'off';
    const pal = skin ? skin.viscolor : vis ? builtinPalette() : [];
    if (!vis || !pal.length) return;
    if (!run) {
      levels.fill(0);
      peaks.fill(0);
      const ctx = vis.getContext('2d');
      if (ctx) paintBackground(ctx, pal);
      return;
    }
    let id = 0;
    const loop = () => {
      drawVis(pal);
      id = requestAnimationFrame(loop);
    };
    id = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(id);
  });

  function cycleViz() {
    vizMode = vizMode === 'spectrum' ? 'scope' : vizMode === 'scope' ? 'off' : 'spectrum';
  }

  // ---------------------------------------------------------------- playlist
  type Row = { item: QueueItem; list: ListName; index: number };
  const rows = $derived<Row[]>([
    ...player.queue.queue.map((it, i) => ({ item: it, list: 'queue' as ListName, index: i })),
    ...player.queue.upcoming.map((it, i) => ({ item: it, list: 'context' as ListName, index: i })),
  ]);
  const current = $derived(player.queue.current ?? item);
  const totalMs = $derived(rows.reduce((t, r) => t + (r.item.durationMs || 0), 0));
  const pl = $derived(
    skin
      ? { normal: skin.pledit.normal, current: skin.pledit.current, bg: skin.pledit.normalBg, sel: skin.pledit.selectedBg, font: skin.pledit.font }
      : null,
  );
  const plStyle = $derived(
    `width:${W * s}px;height:${PL_H * s}px;--s:${s};` +
      (pl ? `--pl-normal:${pl.normal};--pl-current:${pl.current};--pl-bg:${pl.bg};--pl-sel:${pl.sel};` : '') +
      (pl?.font ? `--pl-font:"${pl.font.replace(/"/g, '')}";` : ''),
  );

  function jumpRow(i: number) {
    const r = rows[i];
    if (r) player.jump(r.list, r.index);
  }
  function plKey(e: KeyboardEvent) {
    if (!rows.length) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      e.stopPropagation();
      const d = e.key === 'ArrowDown' ? 1 : -1;
      selected = Math.max(0, Math.min(rows.length - 1, (selected ?? -1) + d));
      (e.currentTarget as HTMLElement).querySelector(`[data-row="${selected}"]`)?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter' && selected !== null) {
      e.preventDefault();
      e.stopPropagation();
      jumpRow(selected);
    }
  }

  const rowText = (it: QueueItem) => {
    const a = artistsText(it);
    return a ? `${a} - ${it.name}` : it.name;
  };

  const mainH = $derived(shaded ? 14 : H);
  const mainStyle = $derived(
    `width:${W}px;height:${mainH}px;transform:scale(${s});` + (skin?.images.main && !shaded ? `background-image:url("${skin.images.main}");` : ''),
  );
  $effect(() => { onSize?.(W * s, mainH * s + (plOpen ? PL_H * s : 0)); });
  const press = (k: string) => () => (pressed = k);
  const pr = (k: string) => pressed === k;
</script>

<svelte:window onpointerup={() => (pressed = null)} onblur={() => (focused = false)} onfocus={() => (focused = true)} />

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="winamp"
  class:builtin={!skin}
  bind:this={root}
  tabindex="0"
  role="application"
  aria-label="Mini player"
  onkeydown={onKey}
  style="--s:{s};width:{W * s}px"
>
  <div class="frame" style="width:{W * s}px;height:{mainH * s}px">
    <div class="main" style={mainStyle}>
      <!-- title bar -->
      {#if shaded}
        <div class="sprite titlebar" data-tauri-drag-region style={sp('titlebar', 27, 29, 275, 14, 0, 0)}>
          {#if !skin}<span class="tb-text" data-tauri-drag-region>{item ? `${item.name}` : 'SPOTIDWID'}</span>{/if}
        </div>
      {:else}
        <div class="sprite titlebar" class:inactive={!focused} data-tauri-drag-region style={sp('titlebar', 27, focused ? 0 : 15, 275, 14, 0, 0)}>
          {#if !skin}<span class="tb-text" data-tauri-drag-region>SPOTIDWID</span>{/if}
        </div>
      {/if}
      <button class="sprite hit tb" title="Load skin" aria-label="Load skin" style={sp('titlebar', 0, pr('opt') ? 9 : 0, 9, 9, 6, 3)} onpointerdown={press('opt')} onclick={() => onEject?.()}>
        {#if !skin}<svg viewBox="0 0 9 9"><circle cx="4.5" cy="4.5" r="1.6" /></svg>{/if}
      </button>
      <button class="sprite hit tb" title="Minimize" aria-label="Minimize" style={sp('titlebar', 9, pr('min') ? 9 : 0, 9, 9, 244, 3)} onpointerdown={press('min')} onclick={() => onMinimize?.()}>
        {#if !skin}<svg viewBox="0 0 9 9"><rect x="2" y="6" width="5" height="1.2" /></svg>{/if}
      </button>
      <button
        class="sprite hit tb"
        title={shaded ? 'Full size' : 'Window shade'}
        aria-label={shaded ? 'Full size' : 'Window shade'}
        style={shaded ? sp('titlebar', pr('shade') ? 9 : 0, 27, 9, 9, 254, 3) : sp('titlebar', pr('shade') ? 9 : 0, 18, 9, 9, 254, 3)}
        onpointerdown={press('shade')}
        onclick={() => (shaded = !shaded)}
      >
        {#if !skin}<svg viewBox="0 0 9 9"><rect x="2" y="2" width="5" height="1.2" /><rect x="2" y="5.8" width="5" height="1.2" /></svg>{/if}
      </button>
      <button class="sprite hit tb" title="Close mini player" aria-label="Close mini player" style={sp('titlebar', 18, pr('close') ? 9 : 0, 9, 9, 264, 3)} onpointerdown={press('close')} onclick={() => onClose?.()}>
        {#if !skin}<svg viewBox="0 0 9 9"><path d="M2.2 2.2l4.6 4.6M6.8 2.2l-4.6 4.6" stroke="currentColor" stroke-width="1.3" fill="none" /></svg>{/if}
      </button>

      {#if !shaded}
        {#if !skin}
          <div class="lcd" style={at(9, 22, 98, 40)}></div>
          <div class="lcd" style={at(108, 23, 160, 12)}></div>
          <span class="colon" style={at(70, 26, 6, 13)}>:</span>
        {/if}

        <!-- play state indicator -->
        <div class="sprite" style={sp('playpaus', player.playing ? 36 : 39, 0, 3, 9, 24, 28)}></div>
        <div class="sprite ps" style={sp('playpaus', playState === 'play' ? 0 : playState === 'pause' ? 9 : 18, 0, 9, 9, 26, 28)}>
          {#if !skin}
            <svg viewBox="0 0 9 9">
              {#if playState === 'play'}<path d="M2 1.5v6l5-3z" />{:else if playState === 'pause'}<path d="M2 1.5h2v6H2zM5 1.5h2v6H5z" />{:else}<path d="M2 2h5v5H2z" />{/if}
            </svg>
          {/if}
        </div>

        <!-- time -->
        <button class="sprite hit time" style={at(36, 26, 63, 13)} title="Toggle elapsed / remaining" aria-label={remaining ? 'Showing remaining time' : 'Showing elapsed time'} onclick={() => (remaining = !remaining)}></button>
        {#if showTime && remaining}
          {#if skin}
            {#if numKey === 'nums_ex'}
              <div class="sprite nohit" style={sp('nums_ex', 99, 0, 9, 13, 36, 26)}></div>
            {:else}
              <div class="sprite nohit" style={sp('numbers', 20, 6, 5, 1, 39, 32)}></div>
            {/if}
          {:else}
            <div class="digit nohit" style={at(36, 26, 9, 13)}>-</div>
          {/if}
        {/if}
        {#each DIGIT_X as x, i (x)}
          {#if skin}
            <div class="sprite nohit" style={sp(numKey, showTime ? timeDigits[i] * 9 : 90, 0, 9, 13, x, 26)}></div>
          {:else}
            <div class="digit nohit" style={at(x, 26, 9, 13)}>{showTime ? timeDigits[i] : ''}</div>
          {/if}
        {/each}

        <!-- visualizer -->
        <button class="sprite hit vis" style={at(24, 43, 76, 16)} title="Visualizer: {vizMode} (click to change)" aria-label="Change visualizer" onclick={cycleViz}>
          <canvas bind:this={vis} width="76" height="16"></canvas>
        </button>

        <!-- marquee, kbps, kHz -->
        {#if skin && hasText}
          <div class="clip" style={at(111, 27, 154, 6)}>
            {#each textSprites(marquee, 0, 0) as st, i (i)}<div class="sprite" style={st}></div>{/each}
          </div>
          {#each textSprites(kbps, 111, 43) as st, i (i)}<div class="sprite" style={st}></div>{/each}
          {#each textSprites(khz, 156, 43) as st, i (i)}<div class="sprite" style={st}></div>{/each}
        {:else}
          <div class="clip mq" style={at(111, 25, 154, 9)}>{marquee}</div>
          <div class="small lit" style={at(111, 42, 15, 8)}>{kbps}</div>
          <div class="small lit" style={at(156, 42, 10, 8)}>{khz}</div>
          {#if !skin}
            <div class="small" style={at(127, 42, 20, 8)}>kbps</div>
            <div class="small" style={at(167, 42, 20, 8)}>kHz</div>
          {/if}
        {/if}

        <!-- mono / stereo -->
        <div class="sprite small" style={sp('monoster', 29, 12, 27, 12, 212, 41)}>{#if !skin}mono{/if}</div>
        <div class="sprite small" class:lit={player.playing} style={sp('monoster', 0, player.playing ? 0 : 12, 29, 12, 239, 41)}>{#if !skin}stereo{/if}</div>

        <!-- volume -->
        <div
          class="sprite slider vol"
          role="slider"
          tabindex="-1"
          aria-label="Volume"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(volume * 100)}
          style={sp('volume', 0, Math.round(volume * 27) * 15, 68, 13, 107, 57)}
          onpointerdown={volDown}
          onpointermove={volMove}
          onpointerup={volUp}
          onwheel={volWheel}
        >
          {#if !skin}<div class="fill" style="width:{7 + volume * 54}px"></div>{/if}
          <div class="sprite thumb" style={sp('volume', volDrag !== null ? 0 : 15, 422, 14, 11, volume * 54, 1)}></div>
        </div>

        <!-- balance (display only) -->
        <div class="sprite slider nohit bal" style={sp('balance', 9, 0, 38, 13, 177, 57)}>
          <div class="sprite thumb" style={sp('balance', 15, 422, 14, 11, 12, 1)}></div>
        </div>

        <!-- EQ / PL -->
        <button class="sprite hit tog" title="Equalizer (not available)" aria-label="Equalizer" disabled style={sp('shufrep', 0, 61, 23, 12, 219, 58)}>{#if !skin}EQ{/if}</button>
        <button class="sprite hit tog" class:on={plOpen} title="Playlist" aria-label="Toggle playlist" aria-pressed={plOpen} style={sp('shufrep', 23, plOpen ? 73 : 61, 23, 12, 242, 58)} onclick={() => (plOverride = !plOpen)}>{#if !skin}PL{/if}</button>

        <!-- position bar -->
        <div
          class="sprite slider pos"
          role="slider"
          tabindex="-1"
          aria-label="Seek"
          aria-valuemin={0}
          aria-valuemax={Math.round(duration / 1000)}
          aria-valuenow={Math.round((posFrac * duration) / 1000)}
          style={sp('posbar', 0, 0, 248, 10, 16, 72)}
          onpointerdown={posDown}
          onpointermove={posMove}
          onpointerup={posUp}
          onpointercancel={() => (posDrag = null)}
        >
          {#if !skin}<div class="fill" style="width:{14.5 + posFrac * 219}px"></div>{/if}
          {#if duration > 0 && item}
            <div class="sprite thumb" style={sp('posbar', posDrag !== null ? 278 : 248, 0, 29, 10, posFrac * 219, 0)}></div>
          {/if}
        </div>

        <!-- transport -->
        <button class="sprite hit btn" title="Previous (Z)" aria-label="Previous" style={sp('cbuttons', 0, pr('prev') ? 18 : 0, 23, 18, 16, 88)} onpointerdown={press('prev')} onclick={doPrev}>
          {#if !skin}<svg viewBox="0 0 16 16"><path d="M3 3h2v10H3zM14 3v10L6 8z" /></svg>{/if}
        </button>
        <button class="sprite hit btn" title="Play (X)" aria-label="Play" style={sp('cbuttons', 23, pr('play') ? 18 : 0, 23, 18, 39, 88)} onpointerdown={press('play')} onclick={doPlay}>
          {#if !skin}<svg viewBox="0 0 16 16"><path d="M5 3v10l8-5z" /></svg>{/if}
        </button>
        <button class="sprite hit btn" title="Pause (C)" aria-label="Pause" style={sp('cbuttons', 46, pr('pause') ? 18 : 0, 23, 18, 62, 88)} onpointerdown={press('pause')} onclick={doPause}>
          {#if !skin}<svg viewBox="0 0 16 16"><path d="M4 3h3v10H4zM9 3h3v10H9z" /></svg>{/if}
        </button>
        <button class="sprite hit btn" title="Stop (V)" aria-label="Stop" style={sp('cbuttons', 69, pr('stop') ? 18 : 0, 23, 18, 85, 88)} onpointerdown={press('stop')} onclick={doStop}>
          {#if !skin}<svg viewBox="0 0 16 16"><path d="M4 4h8v8H4z" /></svg>{/if}
        </button>
        <button class="sprite hit btn" title="Next (B)" aria-label="Next" style={sp('cbuttons', 92, pr('next') ? 18 : 0, 22, 18, 108, 88)} onpointerdown={press('next')} onclick={doNext}>
          {#if !skin}<svg viewBox="0 0 16 16"><path d="M11 3h2v10h-2zM2 3v10l8-5z" /></svg>{/if}
        </button>
        <button class="sprite hit btn" title="Open skin" aria-label="Open skin" style={sp('cbuttons', 114, pr('eject') ? 16 : 0, 22, 16, 136, 89)} onpointerdown={press('eject')} onclick={() => onEject?.()}>
          {#if !skin}<svg viewBox="0 0 16 16"><path d="M8 3l5 6H3zM3 11h10v2H3z" /></svg>{/if}
        </button>

        <!-- shuffle / repeat -->
        <button
          class="sprite hit tog wide"
          class:on={shuffleOn}
          title="Shuffle"
          aria-label="Shuffle"
          aria-pressed={shuffleOn}
          style={sp('shufrep', 28, (shuffleOn ? 30 : 0) + (pr('shuf') ? 15 : 0), 47, 15, 164, 89)}
          onpointerdown={press('shuf')}
          onclick={() => player.setShuffle(!shuffleOn)}
        >
          {#if !skin}<svg viewBox="0 0 16 16"><path d="M2 4.5h3l6 7h3M2 11.5h3l6-7h3" fill="none" stroke="currentColor" stroke-width="1.6" /></svg>{/if}
        </button>
        <button
          class="sprite hit tog wide"
          class:on={repeatOn}
          title={player.state.repeat === 'track' ? 'Repeat: one track' : player.state.repeat === 'context' ? 'Repeat: all' : 'Repeat: off'}
          aria-label="Repeat"
          aria-pressed={repeatOn}
          style={sp('shufrep', 0, (repeatOn ? 30 : 0) + (pr('rep') ? 15 : 0), 28, 15, 210, 89)}
          onpointerdown={press('rep')}
          onclick={() => player.cycleRepeat()}
        >
          {#if !skin}<svg viewBox="0 0 16 16"><path d="M3 8V5.5h9.5M10.5 3.5l2 2-2 2M13 8v2.5H3.5M5.5 12.5l-2-2 2-2" fill="none" stroke="currentColor" stroke-width="1.5" /></svg>{/if}
        </button>
        {#if player.state.repeat === 'track'}
          <span class="one nohit" style={at(232, 89, 6, 7)}>1</span>
        {/if}
      {/if}
    </div>
  </div>

  {#if plOpen}
    <div class="playlist" class:skinned={!!skin} style={plStyle}>
      <div class="pl-head">
        <span>Playlist</span>
        <span class="pl-dim">{rows.length} tracks · {fmt(totalMs)}</span>
      </div>
      <div class="pl-list" role="listbox" tabindex="0" aria-label="Up next" onkeydown={plKey}>
        {#if current}
          <div class="pl-row current" title="Now playing">
            <span class="pl-name">▶ {rowText(current)}</span>
            <span class="pl-time">{fmt(current.durationMs)}</span>
          </div>
        {/if}
        {#each rows as r, i (`${r.list}-${r.index}-${r.item.uid ?? r.item.uri}`)}
          <div
            class="pl-row"
            class:sel={selected === i}
            role="option"
            tabindex="-1"
            aria-selected={selected === i}
            data-row={i}
            onclick={() => (selected = i)}
            ondblclick={() => jumpRow(i)}
            onkeydown={(e) => e.key === 'Enter' && jumpRow(i)}
          >
            <span class="pl-name">{i + 1}. {rowText(r.item)}</span>
            <span class="pl-time">{fmt(r.item.durationMs)}</span>
          </div>
        {:else}
          {#if !current}<div class="pl-empty">Nothing queued</div>{/if}
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .winamp {
    position: relative;
    outline: none;
    user-select: none;
    -webkit-user-select: none;
    --pl-normal: var(--text, #d6dbe2);
    --pl-current: var(--accent, #4dffa0);
    --pl-bg: #0c0e10;
    --pl-sel: rgba(255, 255, 255, 0.12);
    --pl-font: Tahoma;
  }
  .winamp:focus-visible .frame {
    box-shadow: 0 0 0 1px var(--accent, #4dffa0);
  }
  .frame {
    position: relative;
    overflow: hidden;
  }
  .main {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    background-repeat: no-repeat;
    image-rendering: pixelated;
  }
  .sprite {
    position: absolute;
    background-repeat: no-repeat;
    image-rendering: pixelated;
    box-sizing: border-box;
  }
  button.sprite {
    padding: 0;
    margin: 0;
    border: 0;
    background-color: transparent;
    color: inherit;
    font: inherit;
    cursor: default;
    outline: none;
  }
  button.sprite:disabled {
    cursor: default;
  }
  .nohit {
    pointer-events: none;
  }
  .clip {
    position: absolute;
    overflow: hidden;
    pointer-events: none;
  }
  .slider {
    touch-action: none;
  }
  .vis canvas {
    display: block;
    width: 76px;
    height: 16px;
    image-rendering: pixelated;
  }

  /* ------------------------------------------------ built-in "Spotidwid Classic" */
  .builtin {
    --lcd: var(--accent, #4dffa0);
  }
  .builtin .main {
    background:
      repeating-linear-gradient(90deg, rgba(255, 255, 255, 0.025) 0 1px, rgba(0, 0, 0, 0.03) 1px 2px),
      linear-gradient(180deg, #34383f 0%, #23262b 55%, #1b1d21 100%);
    box-shadow:
      inset 0 0 0 1px #0b0c0e,
      inset 0 2px rgba(255, 255, 255, 0.08);
    font-family: Tahoma, 'Segoe UI', sans-serif;
    color: #c9ced6;
  }
  .builtin .titlebar {
    display: flex;
    align-items: center;
    justify-content: center;
    background: linear-gradient(180deg, #3e434b, #2a2d33);
    border-bottom: 1px solid #111316;
  }
  .builtin .titlebar.inactive {
    opacity: 0.75;
  }
  .builtin .tb-text {
    font-size: 6px;
    letter-spacing: 1.5px;
    font-weight: 700;
    color: #aeb5bf;
    max-width: 220px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: auto;
  }
  .builtin .tb {
    display: grid;
    place-items: center;
    border-radius: 2px;
    background: #23262b;
    box-shadow: inset 0 0 0 0.5px rgba(255, 255, 255, 0.15);
    color: #aeb5bf;
  }
  .builtin .tb svg {
    width: 9px;
    height: 9px;
    fill: currentColor;
  }
  .builtin .tb:hover {
    color: #fff;
  }
  .builtin .lcd {
    position: absolute;
    border-radius: 2px;
    background: linear-gradient(180deg, #070a09, #0d1311);
    box-shadow:
      inset 0 1px 2px rgba(0, 0, 0, 0.9),
      0 0.5px rgba(255, 255, 255, 0.08);
  }
  .builtin .colon,
  .builtin .digit {
    position: absolute;
    display: grid;
    place-items: center;
    color: var(--lcd);
    font: 700 12px/13px ui-monospace, Menlo, Consolas, monospace;
    text-shadow: 0 0 3px var(--lcd);
  }
  .builtin .ps {
    color: var(--lcd);
  }
  .builtin .ps svg {
    width: 9px;
    height: 9px;
    fill: currentColor;
  }
  .mq {
    color: var(--lcd, #00e000);
    font: 7px/9px ui-monospace, Menlo, Consolas, monospace;
    white-space: pre;
  }
  .small {
    position: absolute;
    font: 6px/8px Tahoma, 'Segoe UI', sans-serif;
    color: #737a85;
    white-space: pre;
    text-transform: uppercase;
    letter-spacing: 0.3px;
  }
  .builtin .small {
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .small.lit {
    color: var(--lcd, #fff);
  }
  .builtin .slider {
    border-radius: 6px;
    background: linear-gradient(180deg, #0b0c0e, #1a1c20);
    box-shadow: inset 0 1px 1px rgba(0, 0, 0, 0.8);
    overflow: visible;
  }
  .builtin .slider .fill {
    position: absolute;
    left: 0;
    top: 3px;
    bottom: 3px;
    border-radius: 3px;
    background: var(--lcd);
    opacity: 0.55;
  }
  .builtin .pos .fill {
    top: 3px;
    bottom: 3px;
  }
  .builtin .thumb {
    border-radius: 6px;
    background: linear-gradient(180deg, #e8ebef, #9aa1ab);
    box-shadow:
      0 0.5px 1px rgba(0, 0, 0, 0.8),
      inset 0 0.5px rgba(255, 255, 255, 0.9);
  }
  .builtin .btn {
    display: grid;
    place-items: center;
    border-radius: 9px;
    background: linear-gradient(180deg, #474c55, #2a2d33);
    box-shadow:
      inset 0 0.5px rgba(255, 255, 255, 0.22),
      0 0.5px 1px rgba(0, 0, 0, 0.8);
    color: #d7dce3;
  }
  .builtin .btn svg {
    width: 9px;
    height: 9px;
    fill: currentColor;
  }
  .builtin .btn:active,
  .builtin .tog:active {
    background: linear-gradient(180deg, #24272c, #383c43);
  }
  .builtin .btn:hover {
    color: #fff;
  }
  .builtin .tog {
    display: grid;
    place-items: center;
    border-radius: 7px;
    background: linear-gradient(180deg, #3c4048, #26292e);
    box-shadow:
      inset 0 0.5px rgba(255, 255, 255, 0.18),
      0 0.5px 1px rgba(0, 0, 0, 0.8);
    color: #7c838e;
    font: 700 6px/1 Tahoma, 'Segoe UI', sans-serif;
    letter-spacing: 0.5px;
  }
  .builtin .tog:disabled {
    opacity: 0.45;
  }
  .builtin .tog.on {
    color: var(--lcd);
    text-shadow: 0 0 3px var(--lcd);
  }
  .builtin .tog svg {
    width: 10px;
    height: 10px;
  }
  .one {
    position: absolute;
    font: 700 5px/7px Tahoma, sans-serif;
    color: var(--lcd, #fff);
    text-align: center;
  }
  .winamp:not(.builtin) .one {
    color: #fff;
    text-shadow: 0 0 1px #000;
  }

  /* ------------------------------------------------ playlist */
  .playlist {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    background: var(--pl-bg);
    color: var(--pl-normal);
    font-family: var(--pl-font), Tahoma, 'Segoe UI', sans-serif;
    font-size: calc(var(--s) * 8px);
    border: calc(var(--s) * 1px) solid #0b0c0e;
    border-top: none;
  }
  .builtin .playlist {
    background: linear-gradient(180deg, #121416, #0c0e10);
  }
  .pl-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0 calc(var(--s) * 4px);
    height: calc(var(--s) * 12px);
    flex: none;
    font-weight: 700;
    letter-spacing: calc(var(--s) * 0.4px);
    text-transform: uppercase;
    font-size: calc(var(--s) * 6.5px);
    border-bottom: calc(var(--s) * 1px) solid rgba(127, 127, 127, 0.25);
  }
  .builtin .pl-head {
    background: linear-gradient(180deg, #2f3238, #222429);
    color: #aeb5bf;
  }
  .pl-dim {
    opacity: 0.7;
    font-weight: 400;
    text-transform: none;
  }
  .pl-list {
    flex: 1;
    overflow-y: auto;
    outline: none;
    padding: calc(var(--s) * 1px) 0;
  }
  .pl-row {
    display: flex;
    align-items: center;
    gap: calc(var(--s) * 4px);
    height: calc(var(--s) * 11px);
    padding: 0 calc(var(--s) * 3px);
    white-space: nowrap;
    cursor: default;
  }
  .pl-row.sel {
    background: var(--pl-sel);
  }
  .pl-row.current {
    color: var(--pl-current);
  }
  .pl-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pl-time {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
  .pl-empty {
    padding: calc(var(--s) * 6px);
    opacity: 0.6;
  }
  .pl-list::-webkit-scrollbar {
    width: calc(var(--s) * 5px);
  }
  .pl-list::-webkit-scrollbar-thumb {
    background: var(--pl-normal);
    opacity: 0.4;
    border-radius: calc(var(--s) * 3px);
  }
</style>
