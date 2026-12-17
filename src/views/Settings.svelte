<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import { backend } from '../lib/backend';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { applyTheme, applyWindowEffect } from '../lib/theme';
  import { writeText as copyText } from '../lib/clipboard';
  import type { AuthStatus, Settings } from '../lib/types';

  let { auth, onauthchange }: { auth: AuthStatus | null; onauthchange: () => void } = $props();
  let s = $state<Settings>({ ...(ui.settings as Settings) });
  let clientId = $state(ui.settings?.client_id ?? '');
  let busy = $state(false);
  const audioChanged = $derived(ui.settings && (s.bitrate !== ui.settings.bitrate || s.normalisation !== ui.settings.normalisation || s.gapless !== ui.settings.gapless));

  async function save(patch: Partial<Settings>, quiet = true) {
    const next = { ...s, ...patch };
    try {
      await backend.saveSettings(next);
      s = next; ui.settings = next;
      applyTheme(next);
      if (!quiet) toast('Saved');
    } catch (e: any) { toast(String(e)); }
  }
  async function saveClientId() {
    await save({ client_id: clientId.trim() }, false);
    onauthchange();
  }
  async function signIn(kind: 'web' | 'playback') {
    busy = true;
    try {
      await backend.signIn(kind);
      if (kind === 'playback') await player.startEngine();
      toast(kind === 'web' ? 'Signed in to your library' : 'Playback is ready on this computer');
      onauthchange();
    } catch (e: any) { toast(String(e)); }
    busy = false;
  }
  async function restartEngine() {
    busy = true;
    try { await backend.engineRestart(); toast(`Audio restarted at ${s.bitrate} kbps`); } catch (e: any) { toast(String(e)); }
    busy = false;
  }
  async function signOut() {
    await backend.signOut();
    onauthchange();
  }
  async function pickSkin() {
    const path = await open({ multiple: false, filters: [{ name: 'Winamp skin', extensions: ['wsz', 'zip'] }] });
    if (typeof path === 'string') { await save({ skin_path: path }, false); }
  }
  const shortcuts: [string, string][] = [
    ['Space', 'Play or pause'], ['Ctrl → / Ctrl ←', 'Next or previous song'], ['Shift → / Shift ←', 'Skip forward or back 10 s'],
    ['Ctrl ↑ / Ctrl ↓', 'Volume up or down'], ['Ctrl Shift M', 'Mute'], ['Ctrl K or Ctrl L', 'Search'], ['Ctrl S', 'Shuffle'], ['Ctrl R', 'Repeat'],
    ['Ctrl Shift Q', 'Queue'], ['Ctrl Shift L', 'Lyrics'], ['Ctrl M', 'Mini player (skins)'], ['Ctrl Shift F', 'Full-screen now playing'],
    ['Alt ← / Alt →', 'Back or forward'], ['Ctrl ,', 'Settings'], ['Media keys', 'Work even when the app is in the background'],
  ];
</script>

<div class="page-pad settings">
  <h1>Settings</h1>

  <section class="glass box">
    <h2>Spotify account</h2>
    <p class="dim">Spotidwid uses your own Spotify developer app, so nothing goes through anyone else's servers.</p>
    <ol class="dim steps">
      <li>Open <button class="link" onclick={() => openUrl('https://developer.spotify.com/dashboard')}>developer.spotify.com/dashboard</button> and create an app (any name).</li>
      <li>Add this Redirect URI: <code>{auth?.redirectUri ?? 'http://127.0.0.1:8989/login'}</code> <button class="link" onclick={() => copyText(auth?.redirectUri ?? 'http://127.0.0.1:8989/login')}>Copy</button></li>
      <li>Tick <b>Web API</b>, save, then paste the app's Client ID here.</li>
    </ol>
    <div class="row">
      <input class="field mono" placeholder="Client ID (32 letters and numbers)" bind:value={clientId} spellcheck="false" />
      <button class="pill primary" onclick={saveClientId} disabled={clientId.trim() === (ui.settings?.client_id ?? '')}>Save</button>
    </div>
    <div class="row status">
      <span class:ok={auth?.web}>{auth?.web ? '✓ Library connected' : 'Library not connected'}</span>
      <button class="pill" disabled={busy || !auth?.clientIdValid} onclick={() => signIn('web')}>{auth?.web ? 'Sign in again' : 'Sign in'}</button>
    </div>
    <div class="row status">
      <span class:ok={auth?.playback}>{auth?.playback ? '✓ Playback on this computer' : 'Playback on this computer not set up'}</span>
      <button class="pill" disabled={busy} onclick={() => signIn('playback')}>{auth?.playback ? 'Sign in again' : 'Set up playback'}</button>
    </div>
    <p class="dim small">Playback needs Spotify Premium. Sign-ins are kept in Windows Credential Manager, never in plain files.</p>
    {#if auth?.web || auth?.playback}<button class="pill danger" onclick={signOut}>Sign out of everything</button>{/if}
  </section>

  <section class="glass box">
    <h2>Look</h2>
    <label class="row"><span>Layout</span>
      <span class="seg">
        <button class:on={s.layout === 'glass'} onclick={() => save({ layout: 'glass' })}>Liquid Glass</button>
        <button class:on={s.layout === 'classic'} onclick={() => save({ layout: 'classic' })}>Classic</button>
      </span>
    </label>
    <label class="row"><span>Appearance</span>
      <span class="seg">{#each ['dark', 'light', 'system'] as a}<button class:on={s.appearance === a} onclick={() => save({ appearance: a as Settings['appearance'] })}>{a[0].toUpperCase() + a.slice(1)}</button>{/each}</span>
    </label>
    {#if s.layout === 'glass'}
      <label class="row"><span>Accent colour</span><input type="color" value={s.accent} onchange={(e) => save({ accent: e.currentTarget.value })} /></label>
    {/if}
    <label class="row"><span>Window background</span>
      <span class="seg">{#each [['mica', 'Mica'], ['acrylic', 'Acrylic'], ['none', 'Solid']] as [v, l]}<button class:on={s.window_effect === v} onclick={() => { save({ window_effect: v as Settings['window_effect'] }); applyWindowEffect(v as Settings['window_effect']); }}>{l}</button>{/each}</span>
    </label>
    <label class="row"><span>Winamp skin (.wsz)</span>
      <span class="row tight">
        <span class="dim small ellipsis">{s.skin_path ? s.skin_path.split(/[\\/]/).pop() : 'Built-in Spotidwid Classic'}</span>
        <button class="pill" onclick={pickSkin}>Choose…</button>
        {#if s.skin_path}<button class="pill" onclick={() => save({ skin_path: null })}>Reset</button>{/if}
        <button class="pill" onclick={() => (ui.mini = true)}>Open mini player</button>
      </span>
    </label>
  </section>

  <section class="glass box">
    <h2>Audio</h2>
    <label class="row"><span>Streaming quality</span>
      <span class="seg">{#each [[96, 'Normal'], [160, 'High'], [320, 'Very high']] as [v, l]}<button class:on={s.bitrate === v} onclick={() => save({ bitrate: v as number })}>{l} · {v} kbps</button>{/each}</span>
    </label>
    <label class="row"><span>Volume normalisation</span><input type="checkbox" checked={s.normalisation} onchange={(e) => save({ normalisation: e.currentTarget.checked })} /></label>
    <label class="row"><span>Gapless playback</span><input type="checkbox" checked={s.gapless} onchange={(e) => save({ gapless: e.currentTarget.checked })} /></label>
    {#if audioChanged || auth?.engineReady}
      <button class="pill" disabled={busy || !auth?.playback} onclick={restartEngine}>Apply audio changes</button>
    {/if}
    <p class="dim small">320 kbps Ogg Vorbis is the best quality Spotify streams to third-party players. Spotify's lossless tier only plays in Spotify's own apps.</p>
  </section>

  <section class="glass box">
    <h2>Keyboard shortcuts</h2>
    <div class="keys">{#each shortcuts as [k, d]}<span class="kbd">{k}</span><span class="dim">{d}</span>{/each}</div>
  </section>

  <p class="dim small">Spotidwid is a personal project, not made by or affiliated with Spotify or Apple.</p>
</div>

<style>
  .settings { max-width: 860px; }
  h1 { font: 700 32px var(--font-display); margin: 8px 0 20px; }
  .box { padding: 20px 22px; margin-bottom: 18px; display: flex; flex-direction: column; gap: 12px; }
  h2 { margin: 0; font-size: 18px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .row.tight { justify-content: flex-end; gap: 8px; min-width: 0; }
  .row .field { flex: 1; }
  .status span { font-size: 14px; color: var(--text-dim); }
  .status span.ok { color: var(--text); }
  .steps { margin: 0; padding-left: 20px; line-height: 1.9; font-size: 14px; }
  code, .mono { font-family: ui-monospace, Consolas, monospace; }
  code { background: var(--surface-hover); padding: 2px 6px; border-radius: 6px; user-select: all; }
  .link { color: var(--accent); font-weight: 600; }
  .small { font-size: 12.5px; margin: 0; }
  .ellipsis { max-width: 200px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .seg { display: inline-flex; background: var(--surface-hover); border-radius: 999px; padding: 3px; }
  .seg button { padding: 6px 12px; border-radius: 999px; font-size: 13px; color: var(--text-dim); }
  .seg button.on { background: var(--accent); color: var(--accent-text); }
  .primary { background: var(--accent); color: var(--accent-text); }
  .danger { align-self: flex-start; color: #ff6b6b; }
  .keys { display: grid; grid-template-columns: max-content 1fr; gap: 8px 16px; align-items: center; font-size: 14px; }
  input[type='checkbox'] { width: 18px; height: 18px; accent-color: var(--accent); }
  input[type='color'] { width: 40px; height: 28px; border: none; background: none; }
</style>
