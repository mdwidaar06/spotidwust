<script lang="ts">
  import { liquid } from '../lib/liquid';
  import Icon from './Icon.svelte';
  import { ui } from '../lib/ui.svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { prefsOf } from '../lib/theme';

  let { minimal = false }: { minimal?: boolean } = $props();
  const win = getCurrentWindow();
  let query = $state('');
  let input: HTMLInputElement | undefined = $state();
  let timer: number | undefined;
  let focused = $state(false);
  const compact = $derived(prefsOf(ui.settings).searchBar === 'compact');
  // Compact search folds into a button unless you're typing or on the search page.
  const folded = $derived(compact && !focused && !query && ui.route.name !== 'search');

  $effect(() => {
    if (ui.searchFocus) input?.focus();
  });
  $effect(() => {
    if (ui.route.name === 'search' && ui.route.q !== undefined && document.activeElement !== input) query = ui.route.q;
  });

  function onInput() {
    clearTimeout(timer);
    timer = window.setTimeout(() => {
      if (ui.route.name === 'search') ui.route = { name: 'search', q: query };
      else ui.go({ name: 'search', q: query });
    }, 250);
  }
</script>

<header class="bar" data-tauri-drag-region>
  <div class="left" data-tauri-drag-region>
    <img src="/logo.svg" alt="" class="logo" data-tauri-drag-region />
    {#if !minimal}
    <button class="icon-btn" aria-label="Back" disabled={!ui.back.length} onclick={() => ui.goBack()}><Icon name="back" /></button>
    <button class="icon-btn" aria-label="Forward" disabled={!ui.forward.length} onclick={() => ui.goForward()}><Icon name="forward" /></button>
    {/if}
  </div>
  <div class="center" data-tauri-drag-region>
    {#if !minimal}
    <button class="icon-btn home" class:on={ui.route.name === 'home'} aria-label="Home" onclick={() => ui.go({ name: 'home' })}><Icon name="home" /></button>
    <label class="search" class:folded use:liquid={{ depth: 22, bezel: 16 }} title={folded ? 'Search (Ctrl K)' : undefined}>
      <Icon name="search" size={18} />
      <input bind:this={input} bind:value={query} oninput={onInput} onfocus={() => { focused = true; if (ui.route.name !== 'search') ui.go({ name: 'search', q: query }); }} onblur={() => (focused = false)} placeholder="What do you want to play?" spellcheck="false" aria-label="Search" />
      <span class="kbd">Ctrl K</span>
    </label>
    {/if}
  </div>
  <div class="right" data-tauri-drag-region>
    {#if ui.me}
      <button class="avatar" title={ui.me.display_name} onclick={() => ui.go({ name: 'settings' })}>
        {#if ui.me.images?.[0]?.url}<img src={ui.me.images[0].url} alt="" />{:else}{(ui.me.display_name ?? '?')[0]}{/if}
      </button>
    {/if}
    {#if !minimal}
    <button class="icon-btn" aria-label="Mini player" title="Mini player (Ctrl+M)" onclick={() => (ui.mini = true)}><Icon name="mini" /></button>
    <button class="icon-btn" aria-label="Settings" onclick={() => ui.go({ name: 'settings' })}><Icon name="settings" /></button>
    {/if}
    <div class="win">
      <button aria-label="Minimize" onclick={() => win.minimize()}><Icon name="minimize" size={16} /></button>
      <button aria-label="Maximize" onclick={() => win.toggleMaximize()}><Icon name="maximize" size={14} /></button>
      <button aria-label="Close" class="close" onclick={() => win.close()}><Icon name="close" size={16} /></button>
    </div>
  </div>
</header>

<style>
  .bar { height: 56px; display: grid; grid-template-columns: 1fr minmax(300px, 620px) 1fr; align-items: center; gap: 12px; padding: 0 0 0 14px; }
  .left, .right, .center { display: flex; align-items: center; gap: 4px; }
  .right { justify-content: flex-end; }
  .logo { width: 26px; height: 26px; margin-right: 8px; }
  .center { gap: 8px; }
  .home { width: 44px; height: 44px; background: var(--surface-active); }
  /* Search expand: compact at rest, opens up when you focus it. */
  .center { justify-content: center; }
  .search { flex: 1; max-width: 360px; display: flex; align-items: center; gap: 10px; height: 44px; padding: 0 14px; border-radius: 999px; background: var(--surface-active); color: var(--text-dim); border: 1px solid transparent; transition: max-width var(--dur-4) var(--ease-spring), border-color var(--dur-2), background var(--dur-2), box-shadow var(--dur-3) var(--ease-out); }
  /* Folded: a round button that springs open into the field. */
  .search.folded { max-width: 44px; padding: 0 13px; cursor: pointer; gap: 0; }
  .search.folded input, .search.folded .kbd { opacity: 0; width: 0; flex: 0; padding: 0; pointer-events: none; }
  .search input { transition: opacity var(--dur-2) var(--ease-out); }
  .search.folded:hover { background: var(--surface-hover); }
  .search:focus-within { max-width: 560px; box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 22%, transparent), 0 10px 30px rgba(0,0,0,.25); }
  .search :global(svg) { transition: color var(--dur-2), scale var(--dur-3) var(--ease-spring); }
  .search:focus-within :global(svg) { color: var(--text); scale: 1.08; }
  .kbd { transition: opacity var(--dur-2), translate var(--dur-3) var(--ease-out); }
  .search:focus-within .kbd { opacity: 0; translate: 6px 0; }
  :root[data-layout='glass'] .search { background: var(--surface); backdrop-filter: var(--blur); border-color: var(--border); }
  .search:focus-within { border-color: var(--text-dim); }
  .search input { flex: 1; background: none; border: 0; outline: none; color: var(--text); font-size: 15px; min-width: 0; }
  .avatar { width: 32px; height: 32px; border-radius: 50%; overflow: hidden; background: var(--accent); color: var(--accent-text); font-weight: 700; margin-right: 4px; }
  .avatar img { width: 100%; height: 100%; object-fit: cover; }
  .win { display: flex; margin-left: 8px; height: 56px; }
  .win button { width: 46px; display: grid; place-items: center; color: var(--text-dim); }
  .win button:hover { background: var(--surface-hover); color: var(--text); }
  .win .close:hover { background: #e81123; color: #fff; }
</style>
