<script lang="ts">
  // Liquid heart: liking fills the heart with a rising wave (slow in, slow out),
  // with a squash before the pop (anticipation), drops that fly off
  // (secondary action) and a settle (follow-through). Unliking drains it.
  let { liked, onclick, size = 20, label }: { liked: boolean; onclick: () => void; size?: number; label?: string } = $props();
  let burst = $state(0);
  let pressed = $state(false);
  const uid = `lh${Math.random().toString(36).slice(2, 8)}`;
  function click() {
    if (!liked) burst++;
    onclick();
  }
  const heart = 'M12 20.5s-8-4.7-8-11a4.5 4.5 0 0 1 8-2.9A4.5 4.5 0 0 1 20 9.5c0 6.3-8 11-8 11z';
</script>

<button
  class="like icon-btn"
  class:liked
  class:pressed
  aria-pressed={liked}
  aria-label={label ?? (liked ? 'Remove from Liked Songs' : 'Save to Liked Songs')}
  onpointerdown={() => (pressed = true)}
  onpointerup={() => (pressed = false)}
  onpointerleave={() => (pressed = false)}
  onclick={click}
  style={`--s:${size}px`}
>
  <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
    <defs><clipPath id={uid}><path d={heart} /></clipPath></defs>
    <g clip-path={`url(#${uid})`}>
      <g class="liquid">
        <path class="wave w2" d="M-24 4 q6 -3 12 0 t12 0 t12 0 t12 0 t12 0 V30 H-24z" />
        <path class="wave w1" d="M-24 4 q6 3 12 0 t12 0 t12 0 t12 0 t12 0 V30 H-24z" />
      </g>
    </g>
    <path class="outline" d={heart} />
  </svg>
  {#key burst}
    {#if burst}
      <span class="drops" aria-hidden="true">{#each Array(7) as _, i (i)}<i style={`--a:${i * (360 / 7) - 90}deg;--d:${i % 2 ? 15 : 19}px`}></i>{/each}</span>
    {/if}
  {/key}
</button>

<style>
  .like { position: relative; overflow: visible; }
  svg { overflow: visible; transition: scale var(--dur-3) var(--ease-spring); }
  .pressed svg { scale: .78; transition-duration: 90ms; }
  .liked:not(.pressed) svg { animation: pop var(--dur-4) var(--ease-out); }
  .outline { fill: none; stroke: currentColor; stroke-width: 1.9; stroke-linejoin: round; transition: stroke var(--dur-2); }
  .liked .outline { stroke: var(--accent); }
  .liked { color: var(--accent); }
  .liquid { transform: translateY(24px); transition: transform 700ms var(--ease-in-out); }
  .liked .liquid { transform: translateY(-2px); }
  .wave { fill: var(--accent); }
  .w2 { opacity: .45; }
  /* The liquid sloshes while it fills, then settles (no endless animation). */
  .liked .w2 { animation: slosh 1.6s linear 1 reverse; }
  .liked .w1 { animation: slosh 1.1s linear 2; }
  @keyframes slosh { from { transform: translateX(0); } to { transform: translateX(12px); } }
  @keyframes pop { 0% { scale: .78; } 45% { scale: 1.28; } 70% { scale: .94; } 100% { scale: 1; } }
  .drops { position: absolute; inset: 0; pointer-events: none; }
  .drops i { position: absolute; left: 50%; top: 50%; width: 5px; height: 5px; margin: -2.5px; border-radius: 50%; background: var(--accent); animation: fly 620ms var(--ease-out) forwards; }
  .drops i:nth-child(odd) { width: 3.5px; height: 3.5px; background: color-mix(in srgb, var(--accent) 60%, white); }
  @keyframes fly { 0% { transform: rotate(var(--a)) translateX(4px) scale(.4); opacity: 0; } 25% { opacity: 1; } 100% { transform: rotate(var(--a)) translateX(var(--d)) scale(0); opacity: 0; } }
  :global(:root[data-animations='off']) .liquid { transition: none; }
  :global(:root[data-animations='off']) .drops { display: none; }
</style>
