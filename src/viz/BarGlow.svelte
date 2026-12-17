<script lang="ts">
  // Full-width liquid visualiser behind the player bar: a smooth curve of the
  // spectrum, bass in the middle spreading out to the treble at both edges,
  // drawn in the album's colour. Fades away when nothing is playing.
  import { onMount } from 'svelte';
  import { player } from '../lib/player.svelte';
  import { motionOff } from '../lib/motion';

  let box: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let raf = 0;
  let mounted = false;
  const N = 32;
  let level = new Float32Array(N);
  let energy = 0;
  let presence = 0; // fades the whole effect in and out

  let cached = '', cachedAt = 0;
  /** The album colour, read at most twice a second (style reads aren't free). */
  function colour() {
    const now = performance.now();
    if (now - cachedAt > 500) {
      const st = getComputedStyle(box);
      cached = st.getPropertyValue('--album').trim() || st.getPropertyValue('--accent').trim() || '#fa2d48';
      cachedAt = now;
    }
    return cached;
  }

  function rgb(c: string): [number, number, number] {
    const h = c.match(/^#([0-9a-f]{6})$/i);
    if (h) { const n = parseInt(h[1], 16); return [n >> 16, (n >> 8) & 255, n & 255]; }
    const m = c.match(/[\d.]+/g);
    return m && m.length >= 3 ? [+m[0], +m[1], +m[2]] : [250, 45, 72];
  }
  const rgba = ([r, g, b]: [number, number, number], a: number) => `rgba(${r | 0}, ${g | 0}, ${b | 0}, ${a})`;
  const lighten = ([r, g, b]: [number, number, number], k: number): [number, number, number] => [r + (255 - r) * k, g + (255 - g) * k, b + (255 - b) * k];

  function resize() {
    // A soft glow needs no detail: draw at half resolution and let it scale.
    const r = box.getBoundingClientRect();
    canvas.width = Math.max(1, Math.round(r.width * 0.5));
    canvas.height = Math.max(1, Math.round(r.height * 0.5));
  }

  function frame() {
    raf = 0;
    if (!mounted) return;
    const src = player.playing && player.viz && !motionOff() ? player.viz.spectrum : null;
    let active = false;
    let sum = 0;
    for (let i = 0; i < N; i++) {
      // Map bars to the spectrum's low/mid range, where music lives.
      const k = src ? src[Math.min(src.length - 1, Math.floor((i / N) ** 1.25 * src.length * 0.8))] ?? 0 : 0;
      const t = Math.min(1, k * 1.1);
      level[i] += (t - level[i]) * (t > level[i] ? 0.35 : 0.08);
      if (level[i] > 0.003) active = true;
      sum += level[i];
    }
    energy += (sum / N - energy) * 0.08;
    presence += ((src ? 1 : 0) - presence) * (src ? 0.06 : 0.04);
    if (presence > 0.01) active = true;
    draw();
    if (!src && active) raf = requestAnimationFrame(frame);
  }

  function draw() {
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const W = canvas.width, H = canvas.height;
    ctx.clearRect(0, 0, W, H);
    const col = rgb(colour());
    // Points from the centre outwards, mirrored.
    const pts: [number, number][] = [];
    const half = N;
    for (let j = -half + 1; j < half; j++) {
      const i = Math.abs(j);
      const x = W / 2 + (j / (half - 1)) * (W / 2);
      const edge = 1 - Math.abs(j) / half * 0.35;
      const y = H - (0.04 * presence + level[i] * 0.85 * edge) * H;
      pts.push([x, y]);
    }
    const path = () => {
      ctx.beginPath();
      ctx.moveTo(0, H);
      ctx.lineTo(pts[0][0], pts[0][1]);
      for (let p = 1; p < pts.length; p++) {
        const [x0, y0] = pts[p - 1], [x1, y1] = pts[p];
        ctx.quadraticCurveTo(x0, y0, (x0 + x1) / 2, (y0 + y1) / 2);
      }
      ctx.lineTo(W, pts[pts.length - 1][1]);
      ctx.lineTo(W, H);
      ctx.closePath();
    };
    const g = ctx.createLinearGradient(0, 0, 0, H);
    g.addColorStop(0, rgba(col, 0));
    g.addColorStop(0.45, rgba(col, 0.35));
    g.addColorStop(1, rgba(col, 0.7));
    if (presence < 0.01) return;
    ctx.globalAlpha = (0.55 + Math.min(0.35, energy * 0.8)) * presence;
    path();
    ctx.fillStyle = g;
    ctx.fill();
    // A soft bright rim along the top of the liquid.
    ctx.globalAlpha = 0.5 * presence;
    ctx.lineWidth = 1;
    ctx.strokeStyle = rgba(lighten(col, 0.4), 1);
    ctx.beginPath();
    ctx.moveTo(pts[0][0], pts[0][1]);
    for (let p = 1; p < pts.length; p++) {
      const [x0, y0] = pts[p - 1], [x1, y1] = pts[p];
      ctx.quadraticCurveTo(x0, y0, (x0 + x1) / 2, (y0 + y1) / 2);
    }
    ctx.stroke();
    ctx.globalAlpha = 1;
  }

  const kick = () => { if (!raf && mounted) raf = requestAnimationFrame(frame); };
  $effect(() => { void player.viz; void player.playing; kick(); });

  onMount(() => {
    mounted = true;
    resize();
    const ro = new ResizeObserver(() => { resize(); kick(); });
    ro.observe(box);
    kick();
    return () => { mounted = false; cancelAnimationFrame(raf); ro.disconnect(); };
  });
</script>

<div class="glow" bind:this={box} aria-hidden="true"><canvas bind:this={canvas}></canvas></div>

<style>
  .glow { position: absolute; inset: 0; border-radius: inherit; overflow: hidden; pointer-events: none; z-index: 0; mask-image: linear-gradient(to bottom, transparent, #000 35%); }
  canvas { width: 100%; height: 100%; display: block; }
</style>
