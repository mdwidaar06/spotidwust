<script lang="ts">
  import Icon from './Icon.svelte';
  import type { Snippet } from 'svelte';
  let { image, kind, title, meta = '', description = '', round = false, onplay, playing = false, onshuffle, actions }: {
    image: string | null; kind: string; title: string; meta?: string; description?: string; round?: boolean;
    onplay?: () => void; playing?: boolean; onshuffle?: () => void; actions?: Snippet;
  } = $props();
  // Spotify descriptions can hold HTML; show only their text (never inject markup into the app).
  const plain = (html: string) => new DOMParser().parseFromString(html, "text/html").body.textContent ?? "";
</script>

<header class="hero">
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
  .hero { position: relative; padding: 28px 28px 8px; overflow: hidden; }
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
