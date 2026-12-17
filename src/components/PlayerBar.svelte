<script lang="ts">
  import Icon from './Icon.svelte';
  import Slider from './Slider.svelte';
  import Waveform from '../viz/Waveform.svelte';
  import Spectrum from '../viz/Spectrum.svelte';
  import DevicesMenu from './DevicesMenu.svelte';
  import SleepMenu from './SleepMenu.svelte';
  import { player } from '../lib/player.svelte';
  import { ui, fmt } from '../lib/ui.svelte';

  let { waveMode = $bindable(true) }: { waveMode?: boolean } = $props();
  let scrub = $state<number | null>(null);
  let devicesOpen = $state(false);
  const item = $derived(player.item);
  const pos = $derived(scrub ?? player.positionMs);

  function panel(p: 'queue' | 'lyrics' | 'nowplaying') {
    ui.rightPanel = ui.rightPanel === p ? null : p;
  }
</script>

<footer class="bar glass">
  <div class="now">
    {#if item}
      <button class="art" onclick={() => panel('nowplaying')} aria-label="Show now playing">
        <img src={item.image ?? ''} alt="" />
      </button>
      <div class="meta">
        <button class="t ellipsis link" onclick={() => (item.show ? ui.go({ name: 'show', id: item.show.id }) : item.album && ui.go({ name: 'album', id: item.album.id }))}>{item.name}</button>
        <div class="s ellipsis">
          {#if item.show}<button class="link" onclick={() => ui.go({ name: 'show', id: item.show!.id })}>{item.show.name}</button>{/if}
          {#each item.artists as a, i}<button class="link" onclick={() => ui.go({ name: 'artist', id: a.id })}>{a.name}</button>{i < item.artists.length - 1 ? ', ' : ''}{/each}
        </div>
      </div>
      <button class="icon-btn" class:on={player.liked} aria-label={player.liked ? 'Remove from Liked Songs' : 'Save to Liked Songs'} onclick={() => player.toggleLike()}>
        <Icon name={player.liked ? 'check' : 'plus'} size={18} />
      </button>
    {/if}
  </div>

  <div class="center">
    <div class="buttons">
      <button class="icon-btn" class:on={player.state.shuffle} aria-label="Shuffle" title="Shuffle (Ctrl+S)" onclick={() => player.setShuffle(!player.state.shuffle)}><Icon name="shuffle" size={18} /></button>
      <button class="icon-btn" aria-label="Previous" onclick={() => player.previous()}><Icon name="prev" size={20} fill /></button>
      <button class="playbtn" aria-label={player.playing ? 'Pause' : 'Play'} onclick={() => player.toggle()}><Icon name={player.playing ? 'pause' : 'play'} size={18} fill /></button>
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
    {#if player.isLocal && player.playing}<div class="mini-spec" aria-hidden="true"><Spectrum bars={10} /></div>{/if}
    {#if player.isLocal}<button class="icon-btn" class:on={waveMode} aria-label="Waveform" title="Waveform or plain bar" onclick={() => (waveMode = !waveMode)}><Icon name="wave" size={18} /></button>{/if}
    <SleepMenu />
    <button class="icon-btn" class:on={ui.rightPanel === 'nowplaying'} aria-label="Now playing view" onclick={() => panel('nowplaying')}><Icon name="music" size={18} /></button>
    <button class="icon-btn" class:on={ui.rightPanel === 'lyrics'} aria-label="Lyrics" title="Lyrics (Ctrl+Shift+L)" onclick={() => panel('lyrics')}><Icon name="lyrics" size={18} /></button>
    <button class="icon-btn" class:on={ui.rightPanel === 'queue'} aria-label="Queue" title="Queue (Ctrl+Shift+Q)" onclick={() => panel('queue')}><Icon name="queue" size={18} /></button>
    <div class="dev">
      <button class="icon-btn" class:on={!!player.remote} aria-label="Connect to a device" onclick={() => (devicesOpen = !devicesOpen)}><Icon name="devices" size={18} /></button>
      {#if devicesOpen}<DevicesMenu onclose={() => (devicesOpen = false)} />{/if}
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
  .now { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .art img { width: 56px; height: 56px; border-radius: 8px; object-fit: cover; display: block; box-shadow: 0 4px 14px rgba(0,0,0,.35); }
  .meta { min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .t { font-size: 14px; font-weight: 600; max-width: 100%; text-align: left; }
  .s { font-size: 12px; color: var(--text-dim); max-width: 100%; }
  .center { display: flex; flex-direction: column; align-items: stretch; gap: 4px; }
  .buttons { display: flex; justify-content: center; align-items: center; gap: 10px; }
  .playbtn { width: 36px; height: 36px; border-radius: 50%; display: grid; place-items: center; background: var(--text); color: var(--bg, #000); transition: transform .1s; }
  :root[data-layout='glass'] .playbtn { background: var(--accent); color: var(--accent-text); width: 40px; height: 40px; }
  .playbtn:hover { transform: scale(1.06); }
  .rep { position: relative; }
  .one { position: absolute; font-size: 8px; font-weight: 800; top: 9px; left: 15px; }
  .progress { display: flex; align-items: center; gap: 8px; }
  .wave { flex: 1; min-width: 0; }
  .time { font-size: 11px; color: var(--text-dim); font-variant-numeric: tabular-nums; min-width: 38px; text-align: center; }
  .right { display: flex; align-items: center; justify-content: flex-end; gap: 2px; }
  .vol { width: 100px; display: flex; }
  .dev { position: relative; }
  .mini-spec { width: 44px; height: 22px; margin-right: 6px; opacity: .8; }
  .remote { position: absolute; left: 0; right: 0; bottom: -2px; text-align: right; padding-right: 22px; font-size: 11px; color: var(--accent); pointer-events: none; }
  @media (max-width: 900px) { .mini-spec, .vol { display: none; } }
</style>
