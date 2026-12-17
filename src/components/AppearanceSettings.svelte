<script lang="ts">
  import { glide } from '../lib/motion';
  import { open } from '@tauri-apps/plugin-dialog';
  import { ui } from '../lib/ui.svelte';
  import { applyTheme, applyWindowEffect, prefsOf, themePresets, accentSwatches, defaultPrefs, type UiPrefs, type ThemePreset } from '../lib/theme';
  import type { Settings } from '../lib/types';

  let { s, save }: { s: Settings; save: (patch: Partial<Settings>, quiet?: boolean) => Promise<void> } = $props();
  const p = $derived(prefsOf(s));
  let css = $state(prefsOf(ui.settings).customCss);
  let saveTimer: number | undefined;

  /** Applies at once (for sliders), saves shortly after. */
  function live(patch: Partial<UiPrefs>) {
    const base = ui.settings ?? s;
    const next = { ...base, ui: { ...base.ui, ...patch, themePreset: 'custom' } };
    ui.settings = next;
    applyTheme(next);
    clearTimeout(saveTimer);
    saveTimer = window.setTimeout(() => save({ ui: next.ui }), 350);
  }
  const setPref = (patch: Partial<UiPrefs>) => save({ ui: { ...(ui.settings ?? s).ui, ...patch } });

  async function usePreset(t: ThemePreset) {
    const prefs = { ...defaultPrefs, ...prefsOf(s), ...t.prefs, themePreset: t.id, customCss: p.customCss, sidebarCollapsed: p.sidebarCollapsed };
    await save({ layout: t.layout, appearance: t.appearance, accent: t.layout === 'glass' ? t.accent : s.accent, ui: prefs });
  }
  function setAccent(color: string) {
    if (s.layout === 'glass') save({ accent: color, ui: { ...s.ui, accentMode: 'custom', themePreset: 'custom' } });
    else setPref({ classicAccent: color, accentMode: 'custom', themePreset: 'custom' });
  }
  async function pickSkin() {
    const path = await open({ multiple: false, filters: [{ name: 'Winamp skin', extensions: ['wsz', 'zip'] }] });
    if (typeof path === 'string') await save({ skin_path: path }, false);
  }
  const currentAccent = $derived(s.layout === 'glass' ? s.accent : p.classicAccent);
  const fonts: [UiPrefs['font'], string][] = [['system', 'Segoe UI'], ['rounded', 'Rounded'], ['condensed', 'Bahnschrift'], ['serif', 'Serif headings'], ['mono', 'Cascadia Mono']];
</script>

<div class="presets">
  {#each themePresets as t (t.id)}
    <button class="preset" class:on={p.themePreset === t.id} onclick={() => usePreset(t)} aria-pressed={p.themePreset === t.id}>
      <span class="thumb" style={`--a:${t.swatch[1]};--b:${t.swatch[0]}`}>
        <span class="mock" class:light={t.appearance === 'light'} class:classic={t.layout === 'classic'}>
          <i class="side"></i><i class="main"></i><i class="bar"></i><i class="dot"></i>
        </span>
      </span>
      <span class="name">{t.name}</span>
    </button>
  {/each}
</div>

<div class="group">
  <div class="row"><span>Layout</span>
    <span class="seg" use:glide>
      <button class:on={s.layout === 'glass'} onclick={() => save({ layout: 'glass' })}>Liquid Glass</button>
      <button class:on={s.layout === 'classic'} onclick={() => save({ layout: 'classic' })}>Classic</button>
    </span>
  </div>
  <div class="row"><span>Appearance</span>
    <span class="seg" use:glide>{#each ['dark', 'light', 'system'] as a}<button class:on={s.appearance === a} onclick={() => save({ appearance: a as Settings['appearance'] })}>{a[0].toUpperCase() + a.slice(1)}</button>{/each}</span>
  </div>
  {#if s.layout === 'classic' && s.appearance !== 'dark'}<p class="dim small">The Classic layout is always dark, like Spotify's own app.</p>{/if}
</div>

<div class="group">
  <div class="row stack-narrow"><span>Accent colour</span>
    <span class="swatches">
      {#each accentSwatches as c}<button class="sw" class:on={p.accentMode === 'custom' && currentAccent?.toLowerCase() === c} style={`--c:${c}`} aria-label="Accent {c}" onclick={() => setAccent(c)}></button>{/each}
      <label class="sw custom" title="Pick any colour" style={`--c:${currentAccent}`}><input type="color" value={currentAccent} onchange={(e) => setAccent(e.currentTarget.value)} /></label>
    </span>
  </div>
  <label class="row"><span>Take the accent from the album art<small class="dim">The player and visualisers always follow the cover; this recolours the rest of the app too</small></span><input type="checkbox" class="switch" checked={p.accentMode === 'album'} onchange={(e) => setPref({ accentMode: e.currentTarget.checked ? 'album' : 'custom' })} /></label>
  <label class="row"><span>Colour-matched headers<small class="dim">Album, playlist and artist pages take their colour from the cover</small></span><input type="checkbox" class="switch" checked={p.headerColor} onchange={(e) => setPref({ headerColor: e.currentTarget.checked })} /></label>
</div>

{#if s.layout === 'glass'}
  <div class="group">
    <div class="row"><span>Window material</span>
      <span class="seg" use:glide>{#each [['mica', 'Mica'], ['acrylic', 'Acrylic'], ['none', 'Solid']] as [v, l]}<button class:on={s.window_effect === v} onclick={() => { save({ window_effect: v as Settings['window_effect'] }); applyWindowEffect(v as Settings['window_effect']); }}>{l}</button>{/each}</span>
    </div>
    <div class="row stack-narrow"><span>Behind the panels</span>
      <span class="seg" use:glide>{#each [['art', 'Album art'], ['gradient', 'Moving gradient'], ['plain', 'Subtle hue']] as [v, l]}<button class:on={p.backdrop === v} onclick={() => setPref({ backdrop: v as UiPrefs['backdrop'] })}>{l}</button>{/each}</span>
    </div>
    <div class="row slider"><span>Colour strength</span><input class="range" type="range" min="0" max="1" step="0.05" value={p.glow} oninput={(e) => live({ glow: Number(e.currentTarget.value) })} /><output>{Math.round(p.glow * 100)}%</output></div>
    <div class="row slider"><span>Glass blur</span><input class="range" type="range" min="0" max="80" step="2" value={p.blur} oninput={(e) => live({ blur: Number(e.currentTarget.value) })} /><output>{p.blur}px</output></div>
    <div class="row slider"><span>Panel opacity</span><input class="range" type="range" min="0.15" max="0.95" step="0.01" value={p.opacity} oninput={(e) => live({ opacity: Number(e.currentTarget.value) })} /><output>{Math.round(p.opacity * 100)}%</output></div>
  </div>
{/if}

<div class="group">
  <div class="row slider"><span>Corner roundness</span><input class="range" type="range" min="0" max="32" step="1" value={p.radius} oninput={(e) => live({ radius: Number(e.currentTarget.value) })} /><output>{p.radius}px</output></div>
  <div class="row slider"><span>Interface size</span><input class="range" type="range" min="0.85" max="1.3" step="0.05" value={p.scale} oninput={(e) => live({ scale: Number(e.currentTarget.value) })} /><output>{Math.round(p.scale * 100)}%</output></div>
  <div class="row"><span>Density</span>
    <span class="seg" use:glide>{#each [['compact', 'Compact'], ['comfortable', 'Comfortable'], ['spacious', 'Spacious']] as [v, l]}<button class:on={p.density === v} onclick={() => setPref({ density: v as UiPrefs['density'] })}>{l}</button>{/each}</span>
  </div>
  <div class="row stack"><span>Font</span>
    <span class="fonts">{#each fonts as [v, l]}<button class="font" class:on={p.font === v} data-font={v} onclick={() => setPref({ font: v })}><b>Aa</b><small>{l}</small></button>{/each}</span>
  </div>
  <div class="row"><span>Visualiser</span>
    <span class="seg" use:glide>{#each [['bars', 'Bars'], ['mirror', 'Mirrored'], ['glow', 'Glow']] as [v, l]}<button class:on={p.vizStyle === v} onclick={() => setPref({ vizStyle: v as UiPrefs['vizStyle'] })}>{l}</button>{/each}</span>
  </div>
  <div class="row"><span>Search in the title bar<small class="dim">A button opens it when you need it (or press Ctrl K)</small></span>
    <span class="seg" use:glide>{#each [['full', 'Always show'], ['compact', 'Button']] as [v, l]}<button class:on={p.searchBar === v} onclick={() => setPref({ searchBar: v as UiPrefs['searchBar'] })}>{l}</button>{/each}</span>
  </div>
  {#if s.layout === 'glass'}<label class="row"><span>Liquid refraction<small class="dim">The player bar, search and menus bend what's behind them</small></span><input type="checkbox" class="switch" checked={p.refraction} onchange={(e) => setPref({ refraction: e.currentTarget.checked })} /></label>{/if}
  <label class="row"><span>Animations</span><input type="checkbox" class="switch" checked={p.animations} onchange={(e) => setPref({ animations: e.currentTarget.checked })} /></label>
  <label class="row"><span>Collapse Your Library to covers<small class="dim">Ctrl B</small></span><input type="checkbox" class="switch" checked={p.sidebarCollapsed} onchange={(e) => setPref({ sidebarCollapsed: e.currentTarget.checked })} /></label>
</div>

<div class="group">
  <div class="row"><span>Winamp skin (.wsz)</span>
    <span class="row tight">
      <span class="dim small ellipsis">{s.skin_path ? s.skin_path.split(/[\\/]/).pop() : 'Built-in Spotidwid Classic'}</span>
      <button class="pill" onclick={pickSkin}>Choose…</button>
      {#if s.skin_path}<button class="pill" onclick={() => save({ skin_path: null })}>Reset</button>{/if}
      <button class="pill" onclick={() => (ui.mini = true)}>Open mini player</button>
    </span>
  </div>
  <p class="dim small">Thousands of classic skins are free at the Winamp Skin Museum (skins.webamp.org). Download a .wsz and choose it here.</p>
</div>

<details class="group css">
  <summary>Custom CSS</summary>
  <p class="dim small">For fine-tuning anything. Every colour, size and font is a CSS variable, for example <code>:root {'{'} --accent: hotpink; --radius: 4px; {'}'}</code> or <code>.bar {'{'} height: 96px; {'}'}</code>. Imports are ignored.</p>
  <textarea class="field mono" rows="8" spellcheck="false" bind:value={css} placeholder=":root {'{'} --accent: #ff4f81; {'}'}"></textarea>
  <div class="row tight left">
    <button class="pill primary" onclick={() => setPref({ customCss: css })}>Apply</button>
    {#if p.customCss}<button class="pill" onclick={() => { css = ''; setPref({ customCss: '' }); }}>Remove</button>{/if}
  </div>
</details>

<div class="row tight left"><button class="pill" onclick={() => usePreset(themePresets[0])}>Reset appearance to default</button></div>

<style>
  .presets { display: grid; grid-template-columns: repeat(auto-fill, minmax(118px, 1fr)); gap: 12px; }
  .preset { display: flex; flex-direction: column; gap: 8px; align-items: stretch; padding: 6px; border-radius: calc(var(--radius-sm) + 4px); border: 2px solid transparent; transition: border-color .15s, transform .15s; }
  .preset:hover { transform: translateY(-2px); }
  .preset.on { border-color: var(--accent); }
  .thumb { aspect-ratio: 4 / 3; border-radius: var(--radius-sm); overflow: hidden; background: radial-gradient(120% 90% at 10% 0%, color-mix(in srgb, var(--a) 55%, var(--b)), var(--b) 70%); padding: 8px; display: block; }
  .mock { position: relative; display: grid; grid-template-columns: 1fr 3fr; grid-template-rows: 1fr 18%; gap: 4px; height: 100%; }
  .mock i { display: block; border-radius: 5px; background: rgba(30, 30, 36, .55); border: 1px solid rgba(255, 255, 255, .12); }
  .mock.light i { background: rgba(255, 255, 255, .65); border-color: rgba(0, 0, 0, .06); }
  .mock.classic i { background: #181818; border: 0; border-radius: 3px; }
  .mock .bar { grid-column: 1 / 3; }
  .mock .dot { position: absolute; right: 8%; bottom: 4%; width: 12%; aspect-ratio: 1; border-radius: 50%; background: var(--a); border: 0; }
  .name { font-size: 13px; font-weight: 600; text-align: center; }
  .group { display: flex; flex-direction: column; gap: 12px; padding-top: 14px; border-top: 1px solid var(--border); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .row > span:first-child { display: flex; flex-direction: column; gap: 2px; }
  .row small { font-size: 12px; }
  .row.tight { justify-content: flex-end; gap: 8px; min-width: 0; }
  .row.left { justify-content: flex-start; }
  .slider { display: grid; grid-template-columns: minmax(120px, 1fr) minmax(120px, 2fr) 48px; }
  output { font: 12px ui-monospace, Consolas, monospace; color: var(--text-dim); text-align: right; }
  .swatches { display: flex; flex-wrap: wrap; gap: 8px; justify-content: flex-end; }
  .sw { width: 26px; height: 26px; border-radius: 50%; background: var(--c); box-shadow: inset 0 0 0 1px rgba(255, 255, 255, .25); transition: transform .12s; position: relative; cursor: pointer; }
  .sw:hover { transform: scale(1.12); }
  .sw.on { box-shadow: 0 0 0 2px var(--surface-strong), 0 0 0 4px var(--c); }
  .sw.custom { background: conic-gradient(red, yellow, lime, aqua, blue, magenta, red); overflow: hidden; }
  .sw.custom input { opacity: 0; position: absolute; inset: 0; width: 100%; height: 100%; cursor: pointer; }
  .fonts { display: grid; grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); gap: 8px; width: 100%; }
  .row.stack { flex-direction: column; align-items: stretch; }
  @container (max-width: 700px) {
    .row.stack-narrow { flex-direction: column; align-items: flex-start; }
    .row.stack-narrow .swatches { justify-content: flex-start; }
  }
  .font { display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 8px 4px; border-radius: var(--radius-sm); background: var(--surface-hover); border: 2px solid transparent; }
  .font.on { border-color: var(--accent); }
  .font b { font-size: 22px; line-height: 1.1; }
  .font small { font-size: 11px; color: var(--text-dim); }
  .font[data-font='rounded'] b { font-family: 'Nunito', 'SF Pro Rounded', ui-rounded, system-ui; }
  .font[data-font='serif'] b { font-family: Georgia, Cambria, serif; }
  .font[data-font='mono'] b { font-family: 'Cascadia Code', Consolas, monospace; }
  .font[data-font='condensed'] b { font-family: 'Bahnschrift SemiBold Condensed', Bahnschrift, 'Arial Narrow', sans-serif; }
  .small { font-size: 12.5px; margin: 0; }
  .ellipsis { max-width: 200px; }
  .css summary { cursor: pointer; font-weight: 600; }
  .css[open] { gap: 10px; }
  .mono, code { font-family: ui-monospace, Consolas, monospace; font-size: 12.5px; }
  code { background: var(--surface-hover); padding: 1px 5px; border-radius: 5px; }
  textarea { resize: vertical; }
</style>
