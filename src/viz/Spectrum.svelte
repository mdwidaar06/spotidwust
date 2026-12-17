<script lang="ts">
  // Bar spectrum analyser that fills its container.
  import { onMount } from 'svelte';
  import { player } from '../lib/player.svelte';

  let { bars = 48, color, glow = false, mirror = false }: { bars?: number; color?: string; glow?: boolean; mirror?: boolean } = $props();

  let box: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let levels: number[] = [];
  let peaks: number[] = [];
  let peakHold: number[] = [];
  let peakVel: number[] = [];
  let raf = 0;
  let mounted = false;

  /** Resample 64 bands to n bars (average when shrinking, interpolate when growing). */
  function resample(src: number[], n: number): number[] {
    const out = new Array<number>(n).fill(0);
    const m = src.length;
    if (!m) return out;
    for (let i = 0; i < n; i++) {
      const a = (i * m) / n;
      const b = ((i + 1) * m) / n;
      if (b - a <= 1) {
        const x = Math.min(m - 1, (a + b) / 2 - 0.5);
        const lo = Math.max(0, Math.floor(x));
        const hi = Math.min(m - 1, lo + 1);
        const t = Math.max(0, x - lo);
        out[i] = src[lo] * (1 - t) + src[hi] * t;
      } else {
        let sum = 0;
        let w = 0;
        for (let k = Math.floor(a); k < Math.ceil(b); k++) {
          const cover = Math.min(b, k + 1) - Math.max(a, k);
          sum += (src[k] ?? 0) * cover;
          w += cover;
        }
        out[i] = w ? sum / w : 0;
      }
    }
    return out;
  }

  function resolveColour(el: Element, c: string | undefined): string {
    const style = getComputedStyle(el);
    const v = c ?? 'var(--accent)';
    const m = v.match(/^var\((--[^,)]+)(?:,\s*([^)]+))?\)$/);
    if (m) return style.getPropertyValue(m[1]).trim() || m[2]?.trim() || '#1db954';
    return v;
  }

  function resize() {
    if (!canvas || !box) return;
    const dpr = Math.min(1.5, window.devicePixelRatio || 1);
    const r = box.getBoundingClientRect();
    canvas.width = Math.max(1, Math.round(r.width * dpr));
    canvas.height = Math.max(1, Math.round(r.height * dpr));
    kick();
  }

  function frame() {
    raf = 0;
    if (!mounted || !canvas) return;
    const n = Math.max(1, Math.round(bars));
    if (levels.length !== n) {
      levels = new Array(n).fill(0);
      peaks = new Array(n).fill(0);
      peakHold = new Array(n).fill(0);
      peakVel = new Array(n).fill(0);
    }
    const live = player.playing && player.viz ? resample(player.viz.spectrum, n) : null;
    let active = false;
    for (let i = 0; i < n; i++) {
      const target = live ? Math.max(0, Math.min(1, live[i])) : 0;
      const v = levels[i];
      levels[i] = target > v ? v + (target - v) * 0.6 : Math.max(target, v - Math.max(0.012, v * 0.08));
      if (levels[i] >= peaks[i]) {
        peaks[i] = levels[i];
        peakHold[i] = 18;
        peakVel[i] = 0;
      } else if (peakHold[i] > 0) peakHold[i]--;
      else {
        peakVel[i] += 0.0016;
        peaks[i] = Math.max(levels[i], peaks[i] - peakVel[i]);
      }
      if (levels[i] > 0.002 || peaks[i] > 0.002) active = true;
    }
    draw(n);
    if (!live && active) raf = requestAnimationFrame(frame);
  }

  function draw(n: number) {
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = Math.min(1.5, window.devicePixelRatio || 1);
    const W = canvas.width;
    const H = canvas.height;
    ctx.clearRect(0, 0, W, H);
    const col = resolveColour(box, color);
    const main = mirror ? H * 0.74 : H;
    const slot = W / n;
    const gap = Math.max(1 * dpr, slot * 0.22);
    const bw = Math.max(1, slot - gap);
    const radius = Math.min(bw / 2, 3 * dpr);
    const capH = Math.max(1.5 * dpr, 2 * dpr);
    const minH = 2 * dpr;

    const pass = (reflect: boolean) => {
      ctx.save();
      if (reflect) {
        ctx.globalAlpha = 0.3;
        ctx.translate(0, main * 2 + 2 * dpr);
        ctx.scale(1, -1);
        ctx.shadowBlur = 0;
      } else if (glow) {
        ctx.shadowColor = col;
        ctx.shadowBlur = 6 * dpr;
      }
      ctx.fillStyle = col;
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        const x = i * slot + gap / 2;
        const h = Math.max(minH, levels[i] * (main - capH - 2 * dpr));
        const y = main - h;
        if (typeof ctx.roundRect === 'function') ctx.roundRect(x, y, bw, h, [radius, radius, 0, 0]);
        else ctx.rect(x, y, bw, h);
      }
      ctx.fill();
      // Peak caps
      ctx.globalAlpha = reflect ? 0.2 : 0.9;
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        if (peaks[i] < 0.01) continue;
        const x = i * slot + gap / 2;
        const y = main - peaks[i] * (main - capH - 2 * dpr) - capH - 1 * dpr;
        ctx.rect(x, y, bw, capH);
      }
      ctx.fill();
      ctx.restore();
    };
    pass(false);
    if (mirror) pass(true);
  }

  function kick() {
    if (!raf && mounted) raf = requestAnimationFrame(frame);
  }

  // Wake the loop when music starts or a frame arrives; also redraw on prop changes.
  $effect(() => {
    void player.viz;
    void player.playing;
    void bars;
    void color;
    void glow;
    void mirror;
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
