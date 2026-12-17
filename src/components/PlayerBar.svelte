<script lang="ts">
  import { thumb } from '../lib/spotify';
  import { liquid } from '../lib/liquid';
  import Icon from './Icon.svelte';
  import Slider from './Slider.svelte';
  import Waveform from '../viz/Waveform.svelte';
  import BarGlow from '../viz/BarGlow.svelte';
  import DevicesMenu from './DevicesMenu.svelte';
  import SleepMenu from './SleepMenu.svelte';
  import LikeButton from './LikeButton.svelte';
  import { magnetic } from '../lib/motion';
  import { player } from '../lib/player.svelte';
  import { ui, fmt } from '../lib/ui.svelte';

  let { waveMode = $bindable(true) }: { waveMode?: boolean } = $props();
  let scrub = $state<number | null>(null);
  let devicesOpen = $state(false);
  let devAnchor = $state<{ x: number; y: number } | null>(null);
  const item = $derived(player.item);
  const pos = $derived(scrub ?? player.positionMs);

  function panel(p: 'queue' | 'lyrics' | 'nowplaying') {
    ui.rightPanel = ui.rightPanel === p ? null : p;
  }
</script>

<footer class="bar glass frost album-tint" use:liquid={{ depth: 40, bezel: 26 }}>
  {#if player.isLocal}<BarGlow />{/if}
  <div class="now">
    {#if item}
      <button class="art" onclick={() => panel('nowplaying')} aria-label="Show now playing">
        {#key item.image}<img src={thumb(item.image) ?? ''} alt="" />{/key}
      </button>
      <div class="meta">
        <button class="t ellipsis link" onclick={() => (item.show ? ui.go({ name: 'show', id: item.show.id }) : item.album && ui.go({ name: 'album', id: item.album.id }))}>{item.name}</button>
        <div class="s ellipsis">
          {#if item.show}<button class="link" onclick={() => ui.go({ name: 'show', id: item.show!.id })}>{item.show.name}</button>{/if}
          {#each item.artists as a, i}<button class="link" onclick={() => ui.go({ name: 'artist', id: a.id })}>{a.name}</button>{i < item.artists.length - 1 ? ', ' : ''}{/each}
        </div>
      </div>
      <LikeButton liked={player.liked} onclick={() => player.toggleLike()} size={19} />
    {/if}
  </div>

  <div class="center">
    <div class="buttons">
      <button class="icon-btn" class:on={player.state.shuffle} aria-label="Shuffle" title="Shuffle (Ctrl+S)" onclick={() => player.setShuffle(!player.state.shuffle)}><Icon name="shuffle" size={18} /></button>
      <button class="icon-btn" aria-label="Previous" onclick={() => player.previous()}><Icon name="prev" size={20} fill /></button>
      <button class="playbtn" class:playing={player.playing} use:magnetic={{ strength: 0.25, radius: 28 }} aria-label={player.playing ? 'Pause' : 'Play'} onclick={() => player.toggle()}>
        <span class="ico play"><Icon name="play" size={18} fill /></span><span class="ico pause"><Icon name="pause" size={18} fill /></span>
      </button>
      <button class="icon-btn" aria-label="Next" onclick={() => player.next()}><Icon name="next" size={20} fill /></button>
      <button class="icon-btn rep" class:on={player.state.repeat !== 'off'} aria-label="Repeat: {player.state.repeat}" title="Repeat (Ctrl+R)" onclick={() => player.cycleRepeat()}>
        <Icon name="repeat" size={18} />{#if player.state.repeat === 'track'}<span class="one">1</span>{/if}
      </button>
    </div>
    <div class="progress">
      <span class="time">{fmt(pos)}</span>
      {#if waveMode && player.isLocal}
        <div class="wave"><Waveform compact /></div>
      {:else}
        <Slider label="Song position" value={pos} max={player.durationMs || 1} step={5000} oninput={(v) => (scrub = v)} onchange={(v) => { scrub = null; player.seek(v); }} />
      {/if}
      <span class="time">{fmt(player.durationMs)}</span>
    </div>
  </div>

  <div class="right">
    {#if player.isLocal}<button class="icon-btn" class:on={waveMode} aria-label="Waveform" title="Waveform or plain bar" onclick={() => (waveMode = !waveMode)}><Icon name="wave" size={18} /></button>{/if}
    <SleepMenu />
    <button class="icon-btn" class:on={ui.rightPanel === 'nowplaying'} aria-label="Now playing view" onclick={() => panel('nowplaying')}><Icon name="music" size={18} /></button>
    <button class="icon-btn" class:on={ui.rightPanel === 'lyrics'} aria-label="Lyrics" title="Lyrics (Ctrl+Shift+L)" onclick={() => panel('lyrics')}><Icon name="lyrics" size={18} /></button>
    <button class="icon-btn" class:on={ui.rightPanel === 'queue'} aria-label="Queue" title="Queue (Ctrl+Shift+Q)" onclick={() => panel('queue')}><Icon name="queue" size={18} /></button>
    <div class="dev">
      <button class="icon-btn" class:on={!!player.remote} aria-label="Connect to a device" onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); devAnchor = { x: r.left + r.width / 2, y: r.top }; devicesOpen = !devicesOpen; }}><Icon name="devices" size={18} /></button>
      {#if devicesOpen}<DevicesMenu anchor={devAnchor} onclose={() => (devicesOpen = false)} />{/if}
    </div>
    <button class="icon-btn" aria-label="Mute" onclick={() => player.toggleMute()}><Icon name={player.state.volume === 0 ? 'mute' : player.state.volume < 0.5 ? 'volumeLow' : 'volume'} size={18} /></button>
    <div class="vol"><Slider label="Volume" value={player.state.volume} max={1} step={0.05} oninput={(v) => player.setVolume(v)} onchange={(v) => player.setVolume(v)} /></div>
    <button class="icon-btn" aria-label="Full screen now playing" onclick={() => ui.go({ name: 'nowplaying' })}><Icon name="expand" size={16} /></button>
  </div>
  {#if player.remote}
    <div class="remote">Playing on {player.remote.name}{player.remote.soloist ? ' (Soloist)' : ''}</div>
  {/if}
</footer>

<style>
  .bar { position: relative; display: grid; grid-template-columns: minmax(200px, 1fr) minmax(320px, 1.4fr) minmax(200px, 1fr); align-items: center; gap: 16px; padding: 10px 16px; height: 84px; }
  :root[data-layout='classic'] .bar { background: var(--bg); border-radius: 0; height: 80px; }
  :root[data-layout='glass'] .bar { margin: 0 var(--gap) var(--gap); border-radius: 26px; }
  .now, .center, .right { position: relative; z-index: 1; }
  .now { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .art img { width: 56px; height: 56px; border-radius: 8px; object-fit: cover; display: block; box-shadow: 0 4px 14px rgba(0,0,0,.35); animation: art-in var(--dur-4) var(--ease-spring); transition: scale var(--dur-3) var(--ease-spring); }
  .art:hover img { scale: 1.05; }
  @keyframes art-in { from { opacity: 0; scale: .85; filter: blur(6px); } to { opacity: 1; scale: 1; filter: blur(0); } }
  .meta { min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .t { font-size: 14px; font-weight: 600; max-width: 100%; text-align: left; }
  .s { font-size: 12px; color: var(--text-dim); max-width: 100%; }
  .center { display: flex; flex-direction: column; align-items: stretch; gap: 4px; }
  .buttons { display: flex; justify-content: center; align-items: center; gap: 10px; }
  .playbtn { width: 36px; height: 36px; border-radius: 50%; display: grid; place-items: center; background: var(--text); color: var(--bg, #000); transition: scale var(--dur-3) var(--ease-spring), background var(--dur-3), box-shadow var(--dur-3); }
  .playbtn .ico { grid-area: 1 / 1; display: grid; transition: opacity var(--dur-2), scale var(--dur-3) var(--ease-spring), rotate var(--dur-3) var(--ease-spring); }
  .playbtn .pause, .playbtn.playing .play { opacity: 0; scale: .4; rotate: -90deg; }
  .playbtn.playing .pause { opacity: 1; scale: 1; rotate: 0deg; }
  .playbtn:active { scale: .9; transition-duration: 60ms; }
  :root[data-layout='glass'] .playbtn { box-shadow: 0 6px 20px color-mix(in srgb, var(--accent) 45%, transparent); }
  :root[data-layout='glass'] .playbtn { background: var(--accent); color: var(--accent-text); width: 40px; height: 40px; }
  .playbtn:hover { scale: 1.08; }
  .rep { position: relative; }
  .one { position: absolute; font-size: 8px; font-weight: 800; top: 9px; left: 15px; }
  .progress { display: flex; align-items: center; gap: 8px; }
  .wave { flex: 1; min-width: 0; }
  .time { font-size: 11px; color: var(--text-dim); font-variant-numeric: tabular-nums; min-width: 38px; text-align: center; }
  .right { display: flex; align-items: center; justify-content: flex-end; gap: 2px; }
  .vol { width: 100px; display: flex; }
  .dev { position: relative; }
  .remote { position: absolute; left: 0; right: 0; bottom: -2px; text-align: right; padding-right: 22px; font-size: 11px; color: var(--accent); pointer-events: none; }
  @media (max-width: 900px) { .vol { display: none; } }
</style>
