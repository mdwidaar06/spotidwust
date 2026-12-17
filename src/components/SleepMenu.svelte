<script lang="ts">
  import Icon from './Icon.svelte';
  import { player } from '../lib/player.svelte';
  let open = $state(false);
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
</script>

<div class="wrap">
  <button class="icon-btn" class:on={!!player.sleep} aria-label={label} title={label} onclick={() => (open = !open)}>
    <Icon name="moon" size={17} />{#if left !== null}<span class="left">{left}</span>{/if}
  </button>
  {#if open}
    <div class="scrim" role="presentation" onclick={() => (open = false)}></div>
    <div class="menu glass" role="menu">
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
  .scrim { position: fixed; inset: 0; z-index: 40; }
  .menu { position: absolute; bottom: 48px; right: -40px; width: 200px; padding: 8px; z-index: 41; background: var(--surface-strong); display: flex; flex-direction: column; }
  h4 { margin: 4px 8px 8px; font-size: 14px; }
  .menu button { text-align: left; padding: 8px 10px; border-radius: 6px; font-size: 14px; }
  .menu button:hover { background: var(--surface-hover); }
  hr { border: 0; border-top: 1px solid var(--border); margin: 4px 0; width: 100%; }
</style>
