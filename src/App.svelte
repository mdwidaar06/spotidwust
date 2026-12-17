<script lang="ts">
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

  // "Accent from album art": recolour the app with each song's cover.
  $effect(() => {
    const image = player.item?.image;
    const mode = prefs.accentMode;
    if (mode !== 'album') { setDynamicAccent(null, ui.settings); return; }
    coverColor(image).then((c) => player.item?.image === image && setDynamicAccent(c, ui.settings));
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

  // Mini player: shrink the window to the skin's size and keep it on top.
  $effect(() => {
    const mini = ui.mini;
    (async () => {
      if (mini) {
        try {
          if (ui.settings?.skin_path) skin = parseWsz(await backend.readSkin(ui.settings.skin_path), ui.settings.skin_path.split(/[\\/]/).pop());
        } catch (e) { toast(`That skin could not be loaded: ${e}`); skin = null; }
        const size = await win.innerSize();
        savedSize = size.toLogical(await win.scaleFactor());
        await win.setMinSize(new LogicalSize(275, 14));
        await win.setSize(new LogicalSize(550, 464));
        await win.setAlwaysOnTop(true);
      } else if (savedSize) {
        await win.setAlwaysOnTop(false);
        await win.setMinSize(new LogicalSize(900, 600));
        await win.setSize(savedSize);
        savedSize = null;
        if (skin) { disposeSkin(skin); skin = null; }
      }
    })();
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
    <div class="art-glow" style={`background-image:url("${player.item.image}")`}></div>
  {:else if prefs.backdrop === 'gradient' || (prefs.backdrop === 'art' && !player.item)}
    <div class="ambient"></div>
  {/if}
{/if}

{#if ui.mini}
  <div class="mini" data-tauri-drag-region>
    <WinampPlayer {skin} scale={2} onClose={() => (ui.mini = false)} onMinimize={() => win.minimize()} onEject={() => ui.go({ name: 'settings' })} />
  </div>
{:else if !loaded}
  <div class="splash" data-tauri-drag-region><img src="/logo.svg" alt="Spotidwid" width="88" height="88" /></div>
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
        {#if ui.rightPanel === 'queue'}<QueuePanel />
        {:else if ui.rightPanel === 'lyrics'}<div class="glass lyrics"><LyricsPanel /></div>
        {:else}<NowPlayingPanel />{/if}
      </aside>
    {/if}
    <footer class="bar"><PlayerBar bind:waveMode /></footer>
  </div>
  {#if auth && !auth.playback && ui.settings?.engine !== 'soloist'}
    <div class="setup-hint glass">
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
  .right > :global(*) { flex: 1; min-height: 0; }
  .lyrics { overflow: hidden; display: flex; flex-direction: column; }
  .art-glow { position: fixed; inset: -20%; background-size: cover; background-position: center; filter: blur(120px) saturate(1.5); opacity: var(--glow, .35); pointer-events: none; z-index: -1; transition: background-image 1s; }
  :global(:root[data-appearance='light']) .art-glow { opacity: calc(var(--glow, .35) * .7); }
  .shell.collapsed { grid-template-columns: 76px 1fr; }
  .shell.collapsed.panel { grid-template-columns: 76px 1fr minmax(280px, 340px); }
  .splash { height: 100%; display: grid; place-items: center; }
  .splash img { animation: pulse 1.4s ease-in-out infinite; }
  @keyframes pulse { 50% { transform: scale(0.92); opacity: .7; } }
  .mini { height: 100%; display: flex; align-items: flex-start; justify-content: flex-start; }
  .setup-hint { position: fixed; right: 20px; bottom: 110px; display: flex; align-items: center; gap: 12px; padding: 10px 12px 10px 16px; font-size: 13px; z-index: 20; }
  @media (max-width: 1100px) { .shell.panel { grid-template-columns: 72px 1fr minmax(260px, 320px); } }
</style>
