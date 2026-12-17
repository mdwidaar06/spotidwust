<script lang="ts">
  import Spectrum from '../viz/Spectrum.svelte';
  import { prefsOf } from '../lib/theme';
  import Icon from './Icon.svelte';
  import { player } from '../lib/player.svelte';
  import { ui } from '../lib/ui.svelte';
  const viz = $derived(prefsOf(ui.settings).vizStyle);
</script>

<aside class="panel glass album-tint">
  {#if player.item}
    {@const item = player.item}
    <div class="scroll">
      <h3 class="ellipsis">{player.queue.contextName ?? item.album?.name ?? 'Now playing'}</h3>
      <img class="art" src={item.image ?? ''} alt="" />
      <div class="row">
        <div class="meta">
          <button class="t link ellipsis" onclick={() => item.album && ui.go({ name: 'album', id: item.album.id })}>{item.name}</button>
          <div class="s">{#if item.show}<button class="link" onclick={() => ui.go({ name: 'show', id: item.show!.id })}>{item.show.name}</button>{/if}{#each item.artists as a, i}<button class="link" onclick={() => ui.go({ name: 'artist', id: a.id })}>{a.name}</button>{i < item.artists.length - 1 ? ', ' : ''}{/each}</div>
        </div>
        <button class="icon-btn" class:on={player.liked} aria-label="Like" onclick={() => player.toggleLike()}><Icon name={player.liked ? 'check' : 'plus'} /></button>
      </div>
      {#if player.isLocal}
        <div class="spec"><Spectrum bars={32} mirror={viz !== 'bars'} glow={viz === 'glow'} /></div>
        <p class="q dim">{player.state.bitrate} kbps · Ogg Vorbis · built-in player</p>
      {/if}
      {#if player.queue.queue[0] || player.queue.upcoming[0]}
        {@const next = player.queue.queue[0] ?? player.queue.upcoming[0]}
        <div class="next glass">
          <div class="nh"><b>Next in queue</b><button class="link dim" onclick={() => (ui.rightPanel = 'queue')}>Open queue</button></div>
          <div class="nr"><img src={next.image ?? ''} alt="" /><div class="ellipsis"><div class="ellipsis">{next.name}</div><div class="dim ellipsis">{next.artists.map((a) => a.name).join(', ') || next.show?.name}</div></div></div>
        </div>
      {/if}
    </div>
  {:else}
    <p class="dim empty">Nothing is playing.</p>
  {/if}
</aside>

<style>
  .panel { min-height: 0; overflow: hidden; display: flex; flex-direction: column; }
  .scroll { overflow-y: auto; padding: 16px 16px calc(var(--under-bar, 0px) + 16px); }
  h3 { margin: 0 0 14px; font-size: 16px; }
  .art { width: 100%; aspect-ratio: 1; object-fit: cover; border-radius: var(--radius-sm); box-shadow: 0 16px 40px rgba(0,0,0,.4); }
  .row { display: flex; align-items: center; gap: 8px; margin-top: 14px; }
  .meta { flex: 1; min-width: 0; }
  .t { font-size: 22px; font-weight: 700; display: block; max-width: 100%; text-align: left; }
  .s { color: var(--text-dim); margin-top: 2px; }
  .spec { height: 60px; margin-top: 18px; }
  .q { font-size: 11px; margin: 6px 0 0; }
  .next { margin-top: 18px; padding: 14px; background: var(--surface-strong); }
  .nh { display: flex; justify-content: space-between; font-size: 14px; margin-bottom: 10px; }
  .nr { display: flex; gap: 10px; align-items: center; font-size: 14px; }
  .nr img { width: 44px; height: 44px; border-radius: 6px; }
  .empty { padding: 20px; }
</style>
