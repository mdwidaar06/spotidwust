<script lang="ts">
  // Seekable full-song waveform. Fills in as the track plays: buckets not heard
  // yet are a thin centre line.
  import { onMount } from 'svelte';
  import { player } from '../lib/player.svelte';
  import { fmt } from '../lib/ui.svelte';

  let {
    barWidth = 2,
    gap = 1,
    height,
    compact = false,
  }: { barWidth?: number; gap?: number; height?: number; compact?: boolean } = $props();

  const h = $derived(height ?? (compact ? 24 : 40));

  let box: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let cssW = $state(0);
  let hoverX = $state<number | null>(null);
  let dragging = $state(false);
  let dragMs = $state(0);
  let raf = 0;
  let mounted = false;

  const duration = $derived(player.durationMs || 0);
  const shownMs = $derived(dragging ? dragMs : Math.min(player.positionMs, duration || player.positionMs));

  /** Horizontal layout of the bars in CSS pixels. */
  function layout(width: number) {
    const slot = barWidth + gap;
    const n = Math.max(1, Math.floor((width + gap) / slot));
    const used = n * slot - gap;
    const offset = Math.max(0, (width - used) / 2);
    return { n, used, offset };
  }

  function msAt(x: number): number {
    if (!duration) return 0;
    const { used, offset } = layout(cssW);
    const f = Math.max(0, Math.min(1, (x - offset) / Math.max(1, used)));
    return f * duration;
  }

  function resolve(style: CSSStyleDeclaration, name: string, fallback: string) {
    return style.getPropertyValue(name).trim() || fallback;
  }

  function draw() {
    raf = 0;
    if (!mounted || !canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const W = canvas.width;
    const H = canvas.height;
    ctx.clearRect(0, 0, W, H);
    if (W < 2 || H < 2) return;

    const style = getComputedStyle(box);
    const accent = resolve(style, '--accent', '#1db954');
    const dim = resolve(style, '--text-dim', '#888');

    const wave = player.waveform ?? [];
    const dur = duration;
    const buckets = dur > 0 ? Math.ceil(dur / 100) : wave.length;
    const { n, used, offset } = layout(W / dpr);
    const bw = barWidth * dpr;
    const slot = (barWidth + gap) * dpr;
    const x0 = offset * dpr;
    const mid = H / 2;
    const line = Math.min(H, 2 * dpr);
    const maxH = H - 1 * dpr;
    const r = bw / 2;

    const path = new Path2D();
    const round = typeof (path as any).roundRect === 'function';
    for (let j = 0; j < n; j++) {
      const x = x0 + j * slot;
      let v = 0;
      if (buckets > 0) {
        const a = Math.floor((j * buckets) / n);
        const b = Math.max(a + 1, Math.floor(((j + 1) * buckets) / n));
        for (let k = a; k < b && k < wave.length; k++) if (wave[k] > v) v = wave[k];
      }
      if (v <= 0) {
        // Not heard yet (or nothing known): thin centre line spanning the slot.
        const w = j === n - 1 ? bw : slot;
        path.rect(x, mid - line / 2, w, line);
      } else {
        const bh = Math.max(line, Math.min(1, v) * maxH);
        if (round) (path as any).roundRect(x, mid - bh / 2, bw, bh, r);
        else path.rect(x, mid - bh / 2, bw, bh);
      }
    }

    ctx.globalAlpha = 0.45;
    ctx.fillStyle = dim;
    ctx.fill(path);

    if (dur > 0 && shownMs > 0) {
      const px = x0 + Math.max(0, Math.min(1, shownMs / dur)) * used * dpr;
      ctx.save();
      ctx.beginPath();
      ctx.rect(0, 0, px, H);
      ctx.clip();
      ctx.globalAlpha = 1;
      ctx.fillStyle = accent;
      ctx.fill(path);
      ctx.restore();
    }
    ctx.globalAlpha = 1;
  }

  function schedule() {
    if (!raf && mounted) raf = requestAnimationFrame(draw);
  }

  // Redraw whenever an input changes; positionMs only changes while playing.
  $effect(() => {
    void player.waveform;
    void duration;
    void shownMs;
    void cssW;
    void h;
    void barWidth;
    void gap;
    schedule();
  });

  function resize() {
    if (!canvas || !box) return;
    const dpr = window.devicePixelRatio || 1;
    const rect = box.getBoundingClientRect();
    cssW = rect.width;
    canvas.width = Math.max(1, Math.round(rect.width * dpr));
    canvas.height = Math.max(1, Math.round(rect.height * dpr));
    schedule();
  }

  const localX = (e: PointerEvent) => e.clientX - box.getBoundingClientRect().left;

  function onDown(e: PointerEvent) {
    if (e.button !== 0 || !duration) return;
    box.setPointerCapture(e.pointerId);
    dragging = true;
    dragMs = msAt(localX(e));
    hoverX = localX(e);
  }
  function onMove(e: PointerEvent) {
    const x = localX(e);
    hoverX = Math.max(0, Math.min(cssW, x));
    if (dragging) dragMs = msAt(x);
  }
  function onUp(e: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    if (box.hasPointerCapture(e.pointerId)) box.releasePointerCapture(e.pointerId);
    player.seek(Math.round(dragMs));
  }
  function onCancel() {
    dragging = false;
    hoverX = null;
  }
  function onLeave() {
    if (!dragging) hoverX = null;
  }
  function onKey(e: KeyboardEvent) {
    if (!duration) return;
    let to: number | null = null;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') to = player.positionMs + 5000;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') to = player.positionMs - 5000;
    else if (e.key === 'PageUp') to = player.positionMs + 30000;
    else if (e.key === 'PageDown') to = player.positionMs - 30000;
    else if (e.key === 'Home') to = 0;
    else if (e.key === 'End') to = Math.max(0, duration - 1000);
    if (to === null) return;
    e.preventDefault();
    player.seek(Math.round(Math.max(0, Math.min(duration, to))));
  }

  onMount(() => {
    mounted = true;
    const ro = new ResizeObserver(resize);
    ro.observe(box);
    resize();
    return () => {
      mounted = false;
      ro.disconnect();
      if (raf) cancelAnimationFrame(raf);
      raf = 0;
    };
  });
</script>

<div
  class="wave"
  class:compact
  class:disabled={!duration}
  style:height="{h}px"
  bind:this={box}
  role="slider"
  tabindex="0"
  aria-label="Seek"
  aria-valuemin={0}
  aria-valuemax={Math.round(duration / 1000)}
  aria-valuenow={Math.round(shownMs / 1000)}
  aria-valuetext="{fmt(shownMs)} of {fmt(duration)}"
  onpointerdown={onDown}
  onpointermove={onMove}
  onpointerup={onUp}
  onpointercancel={onCancel}
  onpointerleave={onLeave}
  onkeydown={onKey}
>
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
  {#if hoverX !== null && duration > 0}
    <div class="hover" style:left="{hoverX}px" aria-hidden="true">
      <span class="tip" class:left={hoverX < 24} class:right={hoverX > cssW - 24}>{fmt(dragging ? dragMs : msAt(hoverX))}</span>
    </div>
  {/if}
</div>

<style>
  .wave {
    position: relative;
    width: 100%;
    cursor: pointer;
    touch-action: none;
    user-select: none;
    outline: none;
    border-radius: 4px;
  }
  .wave.disabled {
    cursor: default;
  }
  .wave:focus-visible {
    box-shadow: 0 0 0 2px var(--accent);
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .hover {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1px;
    margin-left: -0.5px;
    background: var(--text, #fff);
    opacity: 0.8;
    pointer-events: none;
  }
  .tip {
    position: absolute;
    bottom: calc(100% + 4px);
    left: 50%;
    transform: translateX(-50%);
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--surface, #222);
    color: var(--text, #fff);
    font-size: 11px;
    line-height: 14px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.35);
  }
  .tip.left {
    left: 0;
    transform: none;
  }
  .tip.right {
    left: auto;
    right: 0;
    transform: none;
  }
  .compact .tip {
    font-size: 10px;
    line-height: 12px;
    padding: 1px 4px;
  }
</style>
