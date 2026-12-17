<script lang="ts">
  // A thin slider in the style of both apps: grows and shows a knob on hover.
  let { value, max = 1, onchange, oninput, label, step = 0 }: { value: number; max?: number; onchange: (v: number) => void; oninput?: (v: number) => void; label: string; step?: number } = $props();
  let dragging = $state<number | null>(null);
  let el: HTMLDivElement | undefined = $state();
  const shown = $derived(dragging ?? value);
  const pct = $derived(max > 0 ? Math.max(0, Math.min(1, shown / max)) * 100 : 0);

  function at(e: PointerEvent) {
    const r = el!.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * max;
  }
  function down(e: PointerEvent) {
    el!.setPointerCapture(e.pointerId);
    dragging = at(e);
    oninput?.(dragging);
  }
  function move(e: PointerEvent) {
    if (dragging === null) return;
    dragging = at(e);
    oninput?.(dragging);
  }
  function up(e: PointerEvent) {
    if (dragging === null) return;
    onchange(at(e));
    dragging = null;
  }
  function key(e: KeyboardEvent) {
    const s = step || max / 20;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') { onchange(Math.min(max, value + s)); e.preventDefault(); }
    if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') { onchange(Math.max(0, value - s)); e.preventDefault(); }
  }
</script>

<div class="slider" class:drag={dragging !== null} bind:this={el} role="slider" tabindex="0" aria-label={label} aria-valuemin={0} aria-valuemax={max} aria-valuenow={Math.round(shown)}
  onpointerdown={down} onpointermove={move} onpointerup={up} onkeydown={key}>
  <div class="track"><div class="fill" style="width:{pct}%"></div></div>
  <div class="knob" style="left:{pct}%"></div>
</div>

<style>
  .slider { position: relative; height: 16px; display: flex; align-items: center; cursor: pointer; flex: 1; touch-action: none; }
  .track { width: 100%; height: 4px; border-radius: 4px; background: var(--surface-active); overflow: hidden; transition: height .12s; }
  .fill { height: 100%; background: var(--text); border-radius: 4px; }
  .slider:hover .fill, .drag .fill { background: var(--accent); }
  :root[data-layout='glass'] .fill { background: var(--text-dim); }
  .slider:hover .track, .drag .track { height: 6px; }
  .knob { position: absolute; width: 12px; height: 12px; border-radius: 50%; background: var(--text); transform: translateX(-50%); opacity: 0; transition: opacity .12s; box-shadow: 0 2px 6px rgba(0,0,0,.4); pointer-events: none; }
  .slider:hover .knob, .drag .knob, .slider:focus-visible .knob { opacity: 1; }
  .slider:focus-visible { outline: none; }
</style>
