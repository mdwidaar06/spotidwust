<script lang="ts">
  // Hold to confirm: for actions that can't be undone. The fill follows your
  // hold; let go early and it springs back (interruptible), finish and it fires.
  import type { Snippet } from 'svelte';
  let { onconfirm, duration = 1100, children, class: cls = '', color = '#ff4d4d' }: { onconfirm: () => void; duration?: number; children: Snippet; class?: string; color?: string } = $props();
  let el: HTMLButtonElement;
  let raf = 0, start = 0;
  let holding = $state(false);
  let done = $state(false);
  function frame(t: number) {
    const p = Math.min(1, (t - start) / duration);
    // Slow in, fast finish, so the last stretch feels decisive.
    el.style.setProperty('--hold', String(p * p * (3 - 2 * p)));
    if (p < 1) raf = requestAnimationFrame(frame);
    else { holding = false; done = true; onconfirm(); setTimeout(() => { done = false; el?.style.setProperty('--hold', '0'); }, 900); }
  }
  function down(e: PointerEvent) {
    if (e.button !== 0 || done) return;
    el.setPointerCapture(e.pointerId);
    holding = true; start = performance.now(); raf = requestAnimationFrame(frame);
  }
  function up() {
    if (!holding) return;
    holding = false; cancelAnimationFrame(raf);
    el.style.setProperty('--hold', '0');
  }
  function key(e: KeyboardEvent) {
    if ((e.key === 'Enter' || e.key === ' ') && !e.repeat && !holding) { e.preventDefault(); holding = true; start = performance.now(); raf = requestAnimationFrame(frame); }
  }
</script>

<button bind:this={el} class="pill hold {cls}" class:holding class:done style={`--hold-color:${color}`}
  onpointerdown={down} onpointerup={up} onpointercancel={up} onkeydown={key} onkeyup={up} onblur={up}>
  <span class="label">{@render children()}</span>
  <span class="hint" aria-hidden="true">{done ? 'Done' : holding ? 'Keep holding…' : 'Hold'}</span>
</button>

<style>
  .hold { gap: 10px; transition: scale var(--dur-3) var(--ease-spring), color var(--dur-2); }
  .hint { font-size: 11px; font-weight: 600; opacity: .6; padding: 2px 7px; border-radius: 999px; background: color-mix(in srgb, currentColor 12%, transparent); transition: opacity var(--dur-2); }
  .holding, .done { color: #fff; }
  .holding .hint, .done .hint { opacity: 1; }
  .done { animation: confirm var(--dur-4) var(--ease-out); }
  @keyframes confirm { 30% { scale: 1.06; } 100% { scale: 1; } }
</style>
