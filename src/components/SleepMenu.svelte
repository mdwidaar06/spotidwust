<script lang="ts">
  import { liquid } from '../lib/liquid';
  import { popFrom, portal } from '../lib/motion';
  import Icon from './Icon.svelte';
  import { player } from '../lib/player.svelte';
  let open = $state(false);
  let anchor = $state<{ x: number; y: number } | null>(null);
  let now = $state(Date.now());
  $effect(() => {
    if (!player.sleep || !('until' in player.sleep)) return;
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });
  const left = $derived(player.sleep && 'until' in player.sleep ? Math.max(0, Math.ceil((player.sleep.until - now) / 60000)) : null);
  const label = $derived(!player.sleep ? 'Sleep timer' : 'endOfTrack' in player.sleep ? 'Sleep timer: end of song' : `Sleep timer: ${left} min left`);
  function set(minutes: number | 'end' | null) {
    open = false;
    player.setSleep(minutes === null ? null : minutes === 'end' ? { endOfTrack: true } : { until: Date.now() + minutes * 60000 });
  }
  // Fixed above the button that opened it, kept inside the window.
  function place(a: { x: number; y: number } | null) {
    if (!a) return 'right:16px;bottom:100px';
    const left = Math.max(8, Math.min(window.innerWidth - 200 - 8, a.x - 200 / 2));
    return `left:${left}px;bottom:${window.innerHeight - a.y + 14}px`;
  }
</script>

<div class="wrap">
  <button class="icon-btn" class:on={!!player.sleep} aria-label={label} title={label} onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); anchor = { x: r.left + r.width / 2, y: r.top }; open = !open; }}>
    <Icon name="moon" size={17} />{#if left !== null}<span class="left">{left}</span>{/if}
  </button>
  {#if open}
    <div class="scrim" use:portal role="presentation" onclick={() => (open = false)}></div>
    <div class="menu glass frost" role="menu" use:liquid={{ depth: 30, bezel: 20 }} use:portal use:popFrom={anchor} style={place(anchor)}>
      <h4>Sleep timer</h4>
      {#each [5, 15, 30, 45, 60, 90] as m}<button role="menuitem" onclick={() => set(m)}>{m} minutes</button>{/each}
      <button role="menuitem" onclick={() => set('end')}>End of this song</button>
      {#if player.sleep}<hr /><button role="menuitem" onclick={() => set(null)}>Turn off</button>{/if}
    </div>
  {/if}
</div>

<style>
  .wrap { position: relative; }
  .left { position: absolute; font-size: 8px; font-weight: 800; bottom: 4px; right: 3px; }
  .scrim { position: fixed; inset: 0; z-index: 80; }
  .menu { position: fixed; width: 200px; padding: 8px; z-index: 81; background: var(--surface-strong); display: flex; flex-direction: column; box-shadow: 0 24px 60px rgba(0,0,0,.4); }
  h4 { margin: 4px 8px 8px; font-size: 14px; }
  .menu button { text-align: left; padding: 8px 10px; border-radius: 6px; font-size: 14px; }
  .menu button:hover { background: var(--surface-hover); }
  hr { border: 0; border-top: 1px solid var(--border); margin: 4px 0; width: 100%; }
</style>
