<script lang="ts">
  import { liquid } from '../lib/liquid';
  import { popFrom, portal } from '../lib/motion';
  import Icon from './Icon.svelte';
  import { player, type Device } from '../lib/player.svelte';
  import { ui } from '../lib/ui.svelte';
  let { onclose, anchor = null }: { onclose: () => void; anchor?: { x: number; y: number } | null } = $props();
  $effect(() => { player.refreshDevices(); });
  const icon = (d: Device) => (d.type === 'Smartphone' ? 'phone' : d.type === 'Computer' ? 'computer' : 'speaker');
  async function pick(d: Device | null) { await player.useDevice(d); onclose(); }
  async function soloist() { const ok = await player.useSoloist(); if (ok) onclose(); }
  const soloistOn = $derived(ui.settings?.engine === 'soloist');
  // Fixed above the button that opened it, kept inside the window.
  function place(a: { x: number; y: number } | null) {
    if (!a) return 'right:16px;bottom:100px';
    const left = Math.max(8, Math.min(window.innerWidth - 320 - 8, a.x - 320 / 2));
    return `left:${left}px;bottom:${window.innerHeight - a.y + 14}px`;
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />
<div class="scrim" use:portal role="presentation" onclick={onclose}></div>
<div class="menu glass frost" role="menu" use:liquid={{ depth: 30, bezel: 20 }} use:portal use:popFrom={anchor} style={place(anchor)}>
  <h4>Connect to a device</h4>
  <button class="dev" class:on={!player.remote} onclick={() => pick(null)}>
    <Icon name="computer" /> <span><b>This computer</b><small>Spotidwid · built-in player · full queue editing</small></span>
  </button>
  {#if soloistOn}
    <button class="dev" class:on={!!player.remote?.soloist} disabled={player.soloistStarting} onclick={soloist}>
      <Icon name="speaker" /> <span><b>This computer · Spotify Soloist</b><small>{player.soloistStarting ? 'Starting Soloist…' : "Spotify's own player · Spotify Connect"}</small></span>
    </button>
  {/if}
  {#each player.devices.filter((d) => !d.soloist) as d (d.id)}
    <button class="dev" class:on={player.remote?.id === d.id} onclick={() => pick(d)}>
      <Icon name={icon(d)} /> <span><b>{d.name}</b><small>{d.type}{d.volume !== null ? ` · ${d.volume}%` : ''}</small></span>
    </button>
  {:else}
    <p class="dim">Open Spotify on your phone or another device and it will show up here.</p>
  {/each}
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 80; }
  .menu { position: fixed; width: 320px; padding: 14px; z-index: 81; background: var(--surface-strong); box-shadow: 0 24px 60px rgba(0,0,0,.4); }
  h4 { margin: 0 0 10px; font-size: 15px; }
  .dev { display: flex; gap: 12px; align-items: center; width: 100%; text-align: left; padding: 10px; border-radius: var(--radius-sm); }
  .dev:hover { background: var(--surface-hover); }
  .dev.on { color: var(--accent); }
  .dev span { display: flex; flex-direction: column; }
  small { color: var(--text-dim); font-size: 12px; }
  p { font-size: 13px; margin: 8px 4px 0; }
</style>
