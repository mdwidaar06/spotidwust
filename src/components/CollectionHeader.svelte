<script lang="ts">
  import Icon from './Icon.svelte';
  import type { Snippet } from 'svelte';
  import { coverColor } from '../lib/color';
  import { prefsOf } from '../lib/theme';
  import { ui } from '../lib/ui.svelte';
  let { image, kind, title, meta = '', description = '', round = false, onplay, playing = false, onshuffle, actions }: {
    image: string | null; kind: string; title: string; meta?: string; description?: string; round?: boolean;
    onplay?: () => void; playing?: boolean; onshuffle?: () => void; actions?: Snippet;
  } = $props();
  // Spotify descriptions can hold HTML; show only their text (never inject markup into the app).
  let tint = $state<string | null>(null);
  $effect(() => {
    const url = image;
    tint = null;
    if (prefsOf(ui.settings).headerColor) coverColor(url).then((c) => url === image && (tint = c));
  });
  const plain = (html: string) => new DOMParser().parseFromString(html, "text/html").body.textContent ?? "";
</script>

<header class="hero" class:tinted={!!tint} style={tint ? `--tint:${tint}` : ''}>
  {#if image}<div class="bg" style="background-image:url('{image}')"></div>{/if}
  <div class="top">
    {#if image}<img class="art" class:round src={image} alt="" />{:else}<div class="art liked"><Icon name="heart" size={64} fill /></div>{/if}
    <div class="info">
      <span class="kind">{kind}</span>
      <h1 class:long={title.length > 28}>{title}</h1>
      {#if description}<p class="desc dim">{plain(description)}</p>{/if}
      {#if meta}<p class="meta">{meta}</p>{/if}
    </div>
  </div>
  <div class="actions">
    {#if onplay}<button class="play-fab" aria-label={playing ? 'Pause' : 'Play'} onclick={onplay}><Icon name={playing ? 'pause' : 'play'} size={22} fill /></button>{/if}
    {#if onshuffle}<button class="icon-btn big" aria-label="Shuffle play" title="Shuffle play" onclick={onshuffle}><Icon name="shuffle" size={24} /></button>{/if}
    {@render actions?.()}
  </div>
</header>

<style>
  .hero { position: relative; padding: 28px var(--page-pad, 28px) 8px; overflow: hidden; isolation: isolate; }
  .hero.tinted::before { content: ''; position: absolute; inset: 0; z-index: -2; background: linear-gradient(180deg, color-mix(in srgb, var(--tint) 55%, transparent) 0%, color-mix(in srgb, var(--tint) 18%, transparent) 70%, transparent 100%); transition: background .6s; }
  .hero.tinted .bg { opacity: .25; }
  .art { transition: transform .35s cubic-bezier(.2, .8, .2, 1); }
  .art:hover { transform: scale(1.02) rotate(-.4deg); }
  .bg { position: absolute; inset: -40px; background-size: cover; background-position: center; filter: blur(60px) saturate(1.6); opacity: .45; z-index: -1; mask-image: linear-gradient(to bottom, #000 30%, transparent); }
  :root[data-layout='classic'] .bg { opacity: .35; }
  .top { display: flex; align-items: flex-end; gap: 24px; }
  .art { width: 220px; height: 220px; object-fit: cover; border-radius: var(--radius-sm); box-shadow: 0 20px 60px rgba(0,0,0,.45); flex: none; }
  .art.round { border-radius: 50%; }
  .art.liked { display: grid; place-items: center; color: #fff; background: linear-gradient(135deg, #4a2be0, #9fd7c8); }
  :root[data-layout='glass'] .art.liked { background: linear-gradient(135deg, var(--accent), #ff9f5a); }
  .info { min-width: 0; }
  .kind { font-size: 13px; font-weight: 600; }
  h1 { font-family: var(--font-display); font-size: 64px; line-height: 1.05; margin: 6px 0 10px; letter-spacing: -0.03em; font-weight: 800; }
  h1.long { font-size: 40px; }
  .desc { margin: 0 0 6px; font-size: 14px; }
  .desc :global(a) { text-decoration: underline; }
  .meta { margin: 0; font-size: 14px; }
  .actions { display: flex; align-items: center; gap: 18px; padding: 24px 0 12px; }
  .big { width: 44px; height: 44px; }
</style>
