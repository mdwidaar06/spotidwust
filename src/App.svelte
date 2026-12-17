<script lang="ts">
  import { thumb } from './lib/spotify';
  import { onMount } from 'svelte';
  import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window';
  import TitleBar from './components/TitleBar.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import PlayerBar from './components/PlayerBar.svelte';
  import QueuePanel from './components/QueuePanel.svelte';
  import LyricsPanel from './components/LyricsPanel.svelte';
  import NowPlayingPanel from './components/NowPlayingPanel.svelte';
  import ContextMenu from './components/ContextMenu.svelte';
  import Toasts from './components/Toasts.svelte';
  import Home from './views/Home.svelte';
  import Search from './views/Search.svelte';
  import Library from './views/Library.svelte';
  import Liked from './views/Liked.svelte';
  import Playlist from './views/Playlist.svelte';
  import Album from './views/Album.svelte';
  import Artist from './views/Artist.svelte';
  import Show from './views/Show.svelte';
  import Episodes from './views/Episodes.svelte';
  import Top from './views/Top.svelte';
  import Settings from './views/Settings.svelte';
  import NowPlaying from './views/NowPlaying.svelte';
  import Onboarding from './views/Onboarding.svelte';
  import WinampPlayer from './skins/WinampPlayer.svelte';
  import { parseWsz, disposeSkin, type Skin } from './skins/wsz';
  import { backend, events } from './lib/backend';
  import { spotify } from './lib/spotify';
  import { player } from './lib/player.svelte';
  import { ui, toast } from './lib/ui.svelte';
  import { applyTheme, applyWindowEffect, prefsOf, setDynamicAccent } from './lib/theme';
  import { coverColor } from './lib/color';
  import ShortcutsOverlay from './components/ShortcutsOverlay.svelte';
  import type { AuthStatus } from './lib/types';

  let auth = $state<AuthStatus | null>(null);
  let loaded = $state(false);
  let waveMode = $state(true);
  let skin = $state.raw<Skin | null>(null);
  let savedSize: LogicalSize | null = null;
  const win = getCurrentWindow();

  const prefs = $derived(prefsOf(ui.settings));
  let showShortcuts = $state(false);

  // Each song's cover colour: tints the player and visualisers (and the whole
  // accent when "accent from album art" is on).
  $effect(() => {
    const image = player.item?.image;
    void prefs.accentMode;
    if (!image) { setDynamicAccent(null, ui.settings); return; }
    coverColor(thumb(image) ?? image).then((c) => player.item?.image === image && setDynamicAccent(c, ui.settings));
  });

  const needsSetup = $derived(loaded && (!auth?.clientIdValid || !auth?.web));
  const route = $derived(ui.route);

  let startedSoloist = false;
  async function refreshAuth() {
    auth = await backend.authStatus();
    if (auth.web) await loadLibrary();
    const soloist = ui.settings?.engine === 'soloist';
    if (soloist && auth.web && !startedSoloist) {
      startedSoloist = true;
      player.useSoloist();
    } else if (!soloist && auth.playback && !auth.engineReady) {
      try { await player.startEngine(); auth = await backend.authStatus(); } catch (e) { toast(`Playback could not start: ${e}`); }
    }
  }

  function openStartPage() {
    const start = ui.settings?.start_page ?? 'home';
    if (start === 'library') ui.route = { name: 'library' };
    else if (start === 'liked') ui.route = { name: 'liked' };
    else if (start === 'last') {
      try {
        const last = JSON.parse(localStorage.getItem('spotidwid:last-route') ?? 'null');
        if (last && typeof last.name === 'string' && last.name !== 'nowplaying') ui.route = last;
      } catch {}
    }
  }
  async function loadLibrary() {
    try {
      const [me, playlists] = await Promise.all([spotify.me(), spotify.playlists()]);
      ui.me = me; ui.playlists = playlists;
    } catch (e: any) { toast(e.message ?? String(e)); }
  }

  onMount(() => {
    (async () => {
      try {
        ui.settings = await backend.getSettings();
        applyTheme(ui.settings);
        applyWindowEffect(ui.settings.window_effect);
        openStartPage();
        await player.init();
        await events.trayMini(() => (ui.mini = true));
        await refreshAuth();
      } catch (e) { toast(String(e)); }
      loaded = true;
    })();
    const media = matchMedia('(prefers-color-scheme: dark)');
    const onScheme = () => ui.settings && applyTheme(ui.settings);
    media.addEventListener('change', onScheme);
    return () => media.removeEventListener('change', onScheme);
  });

  // Mini player: the window becomes exactly the skin's size, at whole-number
  // scales only (1×, 2×, 3×) so every pixel stays crisp, like Winamp.
  let miniScale = $state(Number(localStorage.getItem('spotidwid:mini-scale')) || 2);
  let miniSize = $state<{ w: number; h: number } | null>(null);
  let miniMenu = $state<{ x: number; y: number } | null>(null);
  function setMiniScale(n: number) {
    miniScale = Math.max(1, Math.min(3, Math.round(n)));
    localStorage.setItem('spotidwid:mini-scale', String(miniScale));
    miniMenu = null;
  }
  $effect(() => {
    const mini = ui.mini;
    (async () => {
      if (mini) {
        try {
          if (ui.settings?.skin_path) skin = parseWsz(await backend.readSkin(ui.settings.skin_path), ui.settings.skin_path.split(/[\\/]/).pop());
        } catch (e) { toast(`That skin could not be loaded: ${e}`); skin = null; }
        if (!savedSize) {
          const size = await win.innerSize();
          savedSize = size.toLogical(await win.scaleFactor());
        }
        document.documentElement.dataset.mini = '1';
        if (ui.settings) applyTheme(ui.settings);
        await win.setAlwaysOnTop(true);
      } else if (savedSize) {
        delete document.documentElement.dataset.mini;
        if (ui.settings) applyTheme(ui.settings);
        await win.setAlwaysOnTop(false);
        await win.setResizable(true);
        await win.setMinSize(new LogicalSize(900, 600));
        await win.setSize(savedSize);
        savedSize = null;
        miniSize = null;
        if (skin) { disposeSkin(skin); skin = null; }
      }
    })();
  });
  // Snap the window to the player's exact size whenever it changes (scale, shade, playlist).
  $effect(() => {
    const sz = miniSize;
    if (!ui.mini || !sz) return;
    (async () => {
      await win.setResizable(false);
      await win.setMinSize(new LogicalSize(sz.w, sz.h));
      await win.setMaxSize(new LogicalSize(sz.w, sz.h));
      await win.setSize(new LogicalSize(sz.w, sz.h));
      await win.setMaxSize(null);
    })().catch(() => {});
  });

  async function toggleSidebar() {
    if (!ui.settings) return;
    const next = { ...ui.settings, ui: { ...ui.settings.ui, sidebarCollapsed: !prefs.sidebarCollapsed } };
    ui.settings = next;
    applyTheme(next);
    backend.saveSettings(next).catch(() => {});
  }

  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    const typing = t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable);
    const ctrl = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    const run = (f: () => void) => { e.preventDefault(); f(); };
    if (ctrl && (k === 'k' || k === 'l') && !e.shiftKey) return run(() => { ui.searchFocus++; });
    if (ctrl && k === ',') return run(() => ui.go({ name: 'settings' }));
    if (ctrl && k === 'b') return run(() => toggleSidebar());
    if (e.key === 'Escape' && showShortcuts) return run(() => (showShortcuts = false));
    if (ctrl && k === 'm' && !e.shiftKey) return run(() => (ui.mini = !ui.mini));
    if (ui.mini && ctrl && k === 'd' && !e.shiftKey) return run(() => setMiniScale(miniScale === 1 ? 2 : 1));
    if (e.key === 'Escape' && route.name === 'nowplaying') return run(() => ui.goBack());
    if (e.altKey && e.key === 'ArrowLeft') return run(() => ui.goBack());
    if (e.altKey && e.key === 'ArrowRight') return run(() => ui.goForward());
    if (typing) return;
    if (e.key === '?' || (ctrl && e.key === '/')) return run(() => (showShortcuts = !showShortcuts));
    if (e.key === ' ' && !ctrl) return run(() => player.toggle());
    if (ctrl && e.key === 'ArrowRight') return run(() => player.next());
    if (ctrl && e.key === 'ArrowLeft') return run(() => player.previous());
    if (e.shiftKey && e.key === 'ArrowRight') return run(() => player.seekBy(10000));
    if (e.shiftKey && e.key === 'ArrowLeft') return run(() => player.seekBy(-10000));
    if (ctrl && e.key === 'ArrowUp') return run(() => player.setVolume(player.state.volume + 0.05));
    if (ctrl && e.key === 'ArrowDown') return run(() => player.setVolume(player.state.volume - 0.05));
    if (ctrl && e.shiftKey && k === 'm') return run(() => player.toggleMute());
    if (ctrl && e.shiftKey && k === 'l') return run(() => (ui.rightPanel = ui.rightPanel === 'lyrics' ? null : 'lyrics'));
    if (ctrl && e.shiftKey && k === 'q') return run(() => (ui.rightPanel = ui.rightPanel === 'queue' ? null : 'queue'));
    if (ctrl && e.shiftKey && k === 'f') return run(() => (route.name === 'nowplaying' ? ui.goBack() : ui.go({ name: 'nowplaying' })));
    if (ctrl && k === 's') return run(() => player.setShuffle(!player.state.shuffle));
    if (ctrl && k === 'r') return run(() => player.cycleRepeat());
  }
</script>

<svelte:window onkeydown={onKey} oncontextmenu={(e) => { if (!(e.target as HTMLElement).closest('input,textarea')) e.preventDefault(); }} />

{#if ui.settings?.layout === 'glass' && !ui.mini}
  {#if prefs.backdrop === 'art' && player.item?.image}
    <div class="art-glow" style={`background-image:url("${thumb(player.item.image)}")`}></div>
  {:else if prefs.backdrop === 'gradient' || (prefs.backdrop === 'art' && !player.item)}
    <div class="ambient"></div>
  {:else}
    <div class="hue" aria-hidden="true"><i></i><i></i><i></i></div>
  {/if}
{/if}

{#if ui.mini}
  <div class="mini" role="presentation" data-tauri-drag-region oncontextmenu={(e) => { e.preventDefault(); miniMenu = { x: e.clientX, y: e.clientY }; }}>
    <WinampPlayer {skin} scale={miniScale} onSize={(w, h) => (miniSize = { w, h })} onClose={() => (ui.mini = false)} onMinimize={() => win.minimize()} onEject={() => ui.go({ name: 'settings' })} />
    {#if miniMenu}
      <div class="mm-scrim" role="presentation" onclick={() => (miniMenu = null)} oncontextmenu={(e) => { e.preventDefault(); miniMenu = null; }}></div>
      <div class="mm" role="menu" style={`left:${Math.min(miniMenu.x, (miniSize?.w ?? 275) - 150)}px;top:${Math.min(miniMenu.y, (miniSize?.h ?? 116) - 120)}px`}>
        {#each [1, 2, 3] as n}<button role="menuitemradio" aria-checked={miniScale === n} class:on={miniScale === n} onclick={() => setMiniScale(n)}><span>{miniScale === n ? '✓' : ''}</span>{n === 1 ? 'Normal size' : n === 2 ? 'Double size' : 'Triple size'}{#if n === 2}<kbd>Ctrl+D</kbd>{/if}</button>{/each}
        <hr />
        <button role="menuitem" onclick={() => { miniMenu = null; ui.mini = false; }}><span></span>Back to Spotidwid</button>
      </div>
    {/if}
  </div>
{:else if !loaded}
  <div class="splash" data-tauri-drag-region>
    <svg class="mark" viewBox="0 0 1024 1024" width="96" height="96" role="img" aria-label="Spotidwid">
      <defs><linearGradient id="sp-bg" x1="0.15" y1="0" x2="0.85" y2="1"><stop offset="0" stop-color="#ff6a7f" /><stop offset="0.5" stop-color="#fb2c5a" /><stop offset="1" stop-color="#c3175f" /></linearGradient></defs>
      <rect width="1024" height="1024" rx="230" fill="url(#sp-bg)" />
      <g fill="#fff">{#each [[262, 160], [380, 380], [498, 560], [616, 320], [734, 120]] as [x, h], i}<rect class="b" style={`--i:${i};--h:${h}`} x={x} y={512 - h / 2} width="76" height={h} rx="38" />{/each}</g>
    </svg>
  </div>
{:else if needsSetup}
  <TitleBar minimal />
  <Onboarding {auth} ondone={refreshAuth} />
{:else}
  <div class="shell" class:panel={ui.rightPanel !== null} class:collapsed={prefs.sidebarCollapsed}>
    <div class="title"><TitleBar /></div>
    <aside class="side"><Sidebar collapsed={prefs.sidebarCollapsed} ontoggle={toggleSidebar} /></aside>
    <main class="main glass">
      {#key route.name === 'search' ? 'search' : JSON.stringify(route)}
        <div class="scroll page-enter">
          {#if route.name === 'home'}<Home />
          {:else if route.name === 'search'}<Search q={route.q ?? ''} />
          {:else if route.name === 'library'}<Library tab={route.tab} />
          {:else if route.name === 'liked'}<Liked />
          {:else if route.name === 'playlist'}<Playlist id={route.id} />
          {:else if route.name === 'album'}<Album id={route.id} />
          {:else if route.name === 'artist'}<Artist id={route.id} />
          {:else if route.name === 'settings'}<Settings {auth} onauthchange={refreshAuth} />
          {:else if route.name === 'nowplaying'}<NowPlaying />
          {:else if route.name === 'show'}<Show id={route.id} />
          {:else if route.name === 'episodes'}<Episodes />
          {:else if route.name === 'top'}<Top />{/if}
        </div>
      {/key}
    </main>
    {#if ui.rightPanel}
      <aside class="right">
        {#key ui.rightPanel}
          <div class="panel-in">
            {#if ui.rightPanel === 'queue'}<QueuePanel />
            {:else if ui.rightPanel === 'lyrics'}<div class="glass lyrics"><LyricsPanel /></div>
            {:else}<NowPlayingPanel />{/if}
          </div>
        {/key}
      </aside>
    {/if}
    <footer class="bar"><PlayerBar bind:waveMode /></footer>
  </div>
  {#if auth && !auth.playback && ui.settings?.engine !== 'soloist'}
    <div class="setup-hint glass frost">
      <span>Music plays on your other devices until you set up playback here.</span>
      <button class="pill primary" onclick={() => ui.go({ name: 'settings' })}>Set up</button>
    </div>
  {/if}
{/if}
<ContextMenu />
<Toasts />
{#if showShortcuts}<ShortcutsOverlay onclose={() => (showShortcuts = false)} />{/if}

<style>
  .shell {
    position: relative; height: 100%;
    display: grid; gap: var(--gap); padding: 0 var(--gap) var(--gap);
    grid-template-columns: minmax(220px, 300px) 1fr;
    grid-template-rows: auto 1fr auto;
    grid-template-areas: 'title title' 'side main' 'bar bar';
  }
  .shell.panel { grid-template-columns: minmax(220px, 300px) 1fr minmax(280px, 340px); grid-template-areas: 'title title title' 'side main right' 'bar bar bar'; }
  .title { grid-area: title; margin: 0 calc(var(--gap) * -1); }
  .side { grid-area: side; min-height: 0; display: flex; }
  .main { grid-area: main; min-height: 0; overflow: hidden; position: relative; }
  .scroll { height: 100%; overflow-y: auto; overflow-x: hidden; }
  .right { grid-area: right; min-height: 0; overflow: hidden; display: flex; flex-direction: column; }
  .bar { grid-area: bar; }
  /* Liquid Glass: the player floats over the bottom of the panels and the
     content scrolls underneath it, so you can see it bend through the glass. */
  :global(:root[data-layout='glass']) .shell { grid-template-rows: auto 1fr 0px; padding-bottom: 0; --under-bar: 96px; }
  :global(:root[data-layout='glass']) .bar { position: absolute; left: 0; right: 0; bottom: 0; z-index: 30; pointer-events: none; }
  :global(:root[data-layout='glass']) .bar > :global(*) { pointer-events: auto; }
  :global(:root[data-layout='glass']) .scroll { padding-bottom: var(--under-bar); }
  .right > :global(*) { flex: 1; min-height: 0; }
  /* Side panels (queue, lyrics, now playing) glide in from the player bar's side. */
  .panel-in { display: flex; flex-direction: column; min-height: 0; animation: panel-in var(--dur-4) var(--ease-spring) both; transform-origin: right bottom; }
  .panel-in > :global(*) { flex: 1; min-height: 0; }
  @keyframes panel-in { from { opacity: 0; translate: 28px 12px; scale: .97; filter: blur(6px); } 55% { filter: blur(0); } to { opacity: 1; translate: 0 0; scale: 1; } }
  .lyrics { overflow: hidden; display: flex; flex-direction: column; }
  .art-glow { position: fixed; inset: -20%; background-size: cover; background-position: center; filter: blur(48px) saturate(1.5); opacity: var(--glow, .35); pointer-events: none; z-index: -1; transition: background-image 1s; }
  :global(:root[data-appearance='light']) .art-glow { opacity: calc(var(--glow, .35) * .7); }
  .shell.collapsed { grid-template-columns: 76px 1fr; }
  .shell.collapsed.panel { grid-template-columns: 76px 1fr minmax(280px, 340px); }
  .splash { height: 100%; display: grid; place-items: center; }
  .mark { animation: mark-in var(--dur-4) var(--ease-spring) both; filter: drop-shadow(0 18px 40px rgba(251, 44, 90, .35)); }
  .mark .b { transform-box: fill-box; transform-origin: center; animation: bar 1.1s var(--ease-in-out) infinite; animation-delay: calc(var(--i) * 110ms); }
  @keyframes bar { 0%, 100% { transform: scaleY(1); } 50% { transform: scaleY(.45); } }
  @keyframes mark-in { from { opacity: 0; scale: .7; } to { opacity: 1; scale: 1; } }
  /* Faint album-colour hue drifting across the whole window. */
  /* Faint album-colour hue drifting across the window. Soft radial gradients
     (no blur filter) moved by transform in small steps, about twice a second:
     the drift still reads as slow motion but costs almost nothing. */
  .hue { position: fixed; inset: 0; z-index: -1; pointer-events: none; overflow: hidden; opacity: calc(var(--glow, .35) * .55); transition: opacity 1s; contain: strict; }
  .hue i { position: absolute; width: 80vmax; height: 80vmax; border-radius: 50%; background: radial-gradient(closest-side, var(--album), transparent 100%); will-change: transform; }
  .hue i:nth-child(1) { left: -25vmax; top: -30vmax; animation: hue-a 46s steps(92) infinite alternate; }
  .hue i:nth-child(2) { right: -30vmax; top: 5vmax; opacity: .6; animation: hue-b 58s steps(116) infinite alternate; }
  .hue i:nth-child(3) { left: 15vmax; bottom: -45vmax; opacity: .45; animation: hue-c 52s steps(104) infinite alternate; }
  @keyframes hue-a { to { transform: translate(18vmax, 12vmax) scale(1.15); } }
  @keyframes hue-b { to { transform: translate(-16vmax, 14vmax) scale(.9); } }
  @keyframes hue-c { to { transform: translate(-10vmax, -16vmax) scale(1.1); } }
  :global(:root[data-appearance='light']) .hue { opacity: calc(var(--glow, .35) * .4); }
  .mini { height: 100%; display: flex; align-items: flex-start; justify-content: flex-start; overflow: hidden; background: #000; }
  .mm-scrim { position: fixed; inset: 0; z-index: 50; }
  /* Winamp-style right-click menu: small, square, system font. */
  .mm { position: fixed; z-index: 51; min-width: 150px; padding: 2px; background: #f0f0f0; color: #000; border: 1px solid #999; box-shadow: 2px 2px 6px rgba(0,0,0,.4); font: 12px 'Segoe UI', Tahoma, sans-serif; }
  .mm button { display: flex; align-items: center; gap: 4px; width: 100%; padding: 3px 8px 3px 2px; text-align: left; color: #000; border-radius: 0; }
  .mm button span { width: 16px; text-align: center; }
  .mm button:hover { background: #0078d7; color: #fff; }
  .mm kbd { margin-left: auto; padding-left: 16px; font: inherit; opacity: .7; }
  .mm hr { border: 0; border-top: 1px solid #ccc; margin: 2px 0; }
  .setup-hint { position: fixed; right: 20px; bottom: 110px; display: flex; align-items: center; gap: 12px; padding: 10px 12px 10px 16px; font-size: 13px; z-index: 20; }
  @media (max-width: 1100px) { .shell.panel { grid-template-columns: 72px 1fr minmax(260px, 320px); } }
</style>
