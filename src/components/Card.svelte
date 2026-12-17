<script lang="ts">
  import { tilt } from '../lib/motion';
  import Icon from './Icon.svelte';
  let { image, title, subtitle = '', round = false, onopen, onplay }: { image: string | null; title: string; subtitle?: string; round?: boolean; onopen: () => void; onplay?: () => void } = $props();
</script>

<div class="card" role="button" tabindex="0" onclick={onopen} onkeydown={(e) => e.key === 'Enter' && onopen()}>
  <div class="art" use:tilt>
    <img class="cover" class:round src={image ?? ''} alt="" loading="lazy" />
    {#if onplay}
      <button class="play-fab" aria-label="Play {title}" onclick={(e) => { e.stopPropagation(); onplay?.(); }}><Icon name="play" size={22} fill /></button>
    {/if}
  </div>
  <div class="t ellipsis">{title}</div>
  {#if subtitle}<div class="s dim">{subtitle}</div>{/if}
</div>

<style>
  .card { padding: 12px; border-radius: var(--radius); cursor: pointer; transition: background var(--dur-2), translate var(--dur-3) var(--ease-spring); min-width: 0; }
  .card:active .art { scale: .97; }
  .art { transition: scale var(--dur-3) var(--ease-spring); transform-style: preserve-3d; will-change: transform; }
  .card:hover { background: var(--surface-hover); }
  :root[data-layout='glass'] .card:hover { translate: 0 -3px; }
  .art { position: relative; margin-bottom: 10px; }
  :root[data-layout='glass'] .art img { box-shadow: 0 10px 30px rgba(0,0,0,.35); }
  .play-fab { position: absolute; right: 8px; bottom: 8px; opacity: 0; transform: translateY(10px) scale(.85); width: 46px; height: 46px; }
  .card:hover .play-fab, .card:focus-within .play-fab { opacity: 1; transform: none; }
  .t { font-weight: 600; font-size: 15px; }
  .s { font-size: 13px; margin-top: 4px; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
</style>
