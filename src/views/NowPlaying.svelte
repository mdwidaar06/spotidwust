<script lang="ts">
  import { thumb } from '../lib/spotify';
  import { glide } from '../lib/motion';
  // Full-screen now playing: big artwork backdrop, lyrics, waveform and visualisers.
  import Icon from '../components/Icon.svelte';
  import LyricsPanel from '../components/LyricsPanel.svelte';
  import Spectrum from '../viz/Spectrum.svelte';
  import { prefsOf } from '../lib/theme';
  import Oscilloscope from '../viz/Oscilloscope.svelte';
  import Waveform from '../viz/Waveform.svelte';
  import { player } from '../lib/player.svelte';
  import { ui, fmt, artistsText } from '../lib/ui.svelte';

  let viz = $state<'lyrics' | 'spectrum' | 'scope'>('lyrics');
  const item = $derived(player.item);
  const viz2 = $derived(prefsOf(ui.settings).vizStyle);
</script>

<div class="np album-tint">
  {#if item?.image}<div class="backdrop" style={`background-image:url("${thumb(item.image, 300)}")`}></div>{/if}
  <div class="shade"></div>
  <button class="icon-btn close" title="Close (Esc)" onclick={() => ui.goBack()}><Icon name="chevron-down" /></button>
  <div class="layout">
    <div class="left">
      {#if item?.image}<img class="art" src={item.image} alt="" />{:else}<div class="art empty"><Icon name="music" size={64} /></div>{/if}
      <div class="meta">
        <h1>{item?.name ?? 'Nothing playing'}</h1>
        <p>{artistsText(item)}</p>
      </div>
      <div class="wave"><Waveform height={56} /></div>
      <div class="times dim"><span>{fmt(player.positionMs)}</span><span>{fmt(player.durationMs)}</span></div>
      <div class="controls">
        <button class="icon-btn" class:on={player.state.shuffle} onclick={() => player.setShuffle(!player.state.shuffle)} title="Shuffle"><Icon name="shuffle" /></button>
        <button class="icon-btn" onclick={() => player.previous()} title="Previous"><Icon name="prev" size={28} fill /></button>
        <button class="play-fab big" onclick={() => player.toggle()} title={player.playing ? 'Pause' : 'Play'}><Icon name={player.playing ? 'pause' : 'play'} size={30} fill /></button>
        <button class="icon-btn" onclick={() => player.next()} title="Next"><Icon name="next" size={28} fill /></button>
        <button class="icon-btn" class:on={player.state.repeat !== 'off'} onclick={() => player.cycleRepeat()} title="Repeat"><Icon name="repeat" />{#if player.state.repeat === 'track'}<span class="one">1</span>{/if}</button>
      </div>
    </div>
    <div class="right">
      <div class="tabs" use:glide>{#each [['lyrics', 'Lyrics'], ['spectrum', 'Spectrum'], ['scope', 'Oscilloscope']] as [v, l]}<button class="chip" class:on={viz === v} onclick={() => (viz = v as typeof viz)}>{l}</button>{/each}</div>
      <div class="panel">
        {#if viz === 'lyrics'}<LyricsPanel big />
        {:else if viz === 'spectrum'}<div class="fill"><Spectrum bars={72} mirror={viz2 !== 'bars'} glow={viz2 === 'glow'} /></div>
        {:else}<div class="fill"><Oscilloscope glow lineWidth={3} /></div>{/if}
      </div>
      {#if viz !== 'lyrics' && !player.isLocal}<p class="dim">Visualisers need the music to play on this computer.</p>{/if}
    </div>
  </div>
</div>

<style>
  .np { position: absolute; inset: 0; overflow: hidden; color: #fff; z-index: 5; border-radius: inherit; }
  .backdrop { position: absolute; inset: -80px; background-size: cover; background-position: center; filter: blur(40px) saturate(1.6); transform: scale(1.2); animation: drift 40s steps(80) infinite alternate; will-change: transform; }
  .shade { position: absolute; inset: 0; background: rgba(0, 0, 0, 0.42); }
  @keyframes drift { to { transform: scale(1.35) rotate(8deg); } }
  .close { position: absolute; top: 16px; left: 16px; z-index: 2; color: #fff; }
  .layout { position: relative; height: 100%; display: grid; grid-template-columns: minmax(320px, 460px) 1fr; gap: 56px; padding: 56px 64px 40px; align-items: center; }
  .left { display: flex; flex-direction: column; gap: 14px; }
  .art { width: 100%; aspect-ratio: 1; border-radius: 14px; object-fit: cover; box-shadow: 0 30px 80px rgba(0, 0, 0, .55); }
  .art.empty { display: grid; place-items: center; background: rgba(255, 255, 255, .08); }
  h1 { margin: 6px 0 0; font: 700 26px var(--font-display); }
  .meta p { margin: 2px 0 0; opacity: .75; font-size: 17px; }
  .times { display: flex; justify-content: space-between; font-size: 12px; color: rgba(255, 255, 255, .7); }
  .controls { display: flex; align-items: center; justify-content: center; gap: 22px; }
  .controls .icon-btn { color: #fff; }
  .controls .icon-btn.on { color: var(--accent); }
  .controls .icon-btn { position: relative; }
  .one { position: absolute; top: 0; right: 0; font-size: 9px; font-weight: 800; }
  .play-fab.big { width: 64px; height: 64px; }
  .right { height: 100%; display: flex; flex-direction: column; min-height: 0; gap: 12px; }
  .tabs { display: flex; gap: 8px; }
  .panel { flex: 1; min-height: 0; overflow: auto; }
  .fill { height: 100%; min-height: 300px; }
  @media (max-width: 1000px) { .layout { grid-template-columns: 1fr; overflow: auto; } }
</style>
