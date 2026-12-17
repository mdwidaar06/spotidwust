<script lang="ts">
  // Oscilloscope: draws the latest scope samples as a smooth line.
  import { onMount } from 'svelte';
  import { player } from '../lib/player.svelte';

  let { color, glow = false, lineWidth = 2 }: { color?: string; glow?: boolean; lineWidth?: number } = $props();

  const POINTS = 128;
  let box: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let pts = new Array<number>(POINTS).fill(0);
  let raf = 0;
  let mounted = false;

  function resolveColour(el: Element, c: string | undefined): string {
    const style = getComputedStyle(el);
    const v = c ?? 'var(--accent)';
    const m = v.match(/^var\((--[^,)]+)(?:,\s*([^)]+))?\)$/);
    if (m) return style.getPropertyValue(m[1]).trim() || m[2]?.trim() || '#1db954';
    return v;
  }

  function resize() {
    if (!canvas || !box) return;
    const dpr = window.devicePixelRatio || 1;
    const r = box.getBoundingClientRect();
    canvas.width = Math.max(1, Math.round(r.width * dpr));
    canvas.height = Math.max(1, Math.round(r.height * dpr));
    kick();
  }

  function frame() {
    raf = 0;
    if (!mounted || !canvas) return;
    const scope = player.playing && player.viz ? player.viz.scope : null;
    let active = false;
    for (let i = 0; i < POINTS; i++) {
      let target = 0;
      if (scope && scope.length) {
        // Average the samples that fall into this point.
        const a = Math.floor((i * scope.length) / POINTS);
        const b = Math.max(a + 1, Math.floor(((i + 1) * scope.length) / POINTS));
        let s = 0;
        for (let k = a; k < b; k++) s += scope[k] ?? 0;
        target = Math.max(-1, Math.min(1, s / (b - a)));
      }
      pts[i] += (target - pts[i]) * (scope ? 0.55 : 0.18);
      if (Math.abs(pts[i]) > 0.002) active = true;
    }
    draw();
    if (!scope && active) raf = requestAnimationFrame(frame);
  }

  function draw() {
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const W = canvas.width;
    const H = canvas.height;
    ctx.clearRect(0, 0, W, H);
    const col = resolveColour(box, color);
    const mid = H / 2;
    const amp = H / 2 - lineWidth * dpr - (glow ? 4 * dpr : 0);
    const step = W / (POINTS - 1);
    ctx.save();
    ctx.strokeStyle = col;
    ctx.lineWidth = lineWidth * dpr;
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    if (glow) {
      ctx.shadowColor = col;
      ctx.shadowBlur = 10 * dpr;
    }
    ctx.beginPath();
    const y = (i: number) => mid - pts[i] * amp;
    ctx.moveTo(0, y(0));
    for (let i = 1; i < POINTS - 1; i++) {
      const xc = (i + 0.5) * step;
      const yc = (y(i) + y(i + 1)) / 2;
      ctx.quadraticCurveTo(i * step, y(i), xc, yc);
    }
    ctx.lineTo(W, y(POINTS - 1));
    ctx.stroke();
    ctx.restore();
  }

  function kick() {
    if (!raf && mounted) raf = requestAnimationFrame(frame);
  }

  $effect(() => {
    void player.viz;
    void player.playing;
    void color;
    void glow;
    void lineWidth;
    kick();
  });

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

<div class="viz" bind:this={box}>
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
</div>

<style>
  .viz {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 8px;
    overflow: hidden;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
</style>
