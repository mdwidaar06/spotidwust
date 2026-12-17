<script lang="ts">
  import HoldButton from '../components/HoldButton.svelte';
  import { glide } from '../lib/motion';
  import { open } from '@tauri-apps/plugin-dialog';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import { backend } from '../lib/backend';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { applyTheme } from '../lib/theme';
  import AppearanceSettings from '../components/AppearanceSettings.svelte';
  import Equalizer from '../components/Equalizer.svelte';
  import { writeText as copyText } from '../lib/clipboard';
  import type { AuthStatus, SecretName, SecretStatus, Settings, SoloistStatus } from '../lib/types';
  import type { AppInfo } from '../lib/backend';
  import { events } from '../lib/backend';
  import { onMount } from 'svelte';

  let { auth, onauthchange }: { auth: AuthStatus | null; onauthchange: () => void } = $props();
  let s = $state<Settings>({ ...(ui.settings as Settings) });
  let clientId = $state(ui.settings?.client_id ?? '');
  let busy = $state(false);
  let secrets = $state<SecretStatus>({ client_secret: null, soloist_api_key: null });
  let secretInput = $state<Record<SecretName, string>>({ client_secret: '', soloist_api_key: '' });
  let soloist = $state<SoloistStatus | null>(null);
  let info = $state<AppInfo | null>(null);
  let deviceName = $state(ui.settings?.soloist_device_name ?? 'Spotidwid');

  onMount(() => {
    backend.secretStatus().then((r) => (secrets = r)).catch(() => {});
    backend.soloistStatus().then((r) => (soloist = r)).catch(() => {});
    backend.appInfo().then((r) => (info = r)).catch(() => {});
    const off = events.soloistLog((line) => soloist && (soloist = { ...soloist, log: [...soloist.log, line].slice(-200) }));
    const timer = setInterval(() => backend.soloistStatus().then((r) => (soloist = r)).catch(() => {}), 4000);
    return () => { off.then((f) => f()); clearInterval(timer); };
  });

  const where = (src: SecretStatus[SecretName]) => (src === 'keyring' ? 'Saved in Windows Credential Manager' : src === 'env' ? 'Read from your .env file' : 'Not set');
  async function saveSecret(name: SecretName, clear = false) {
    try {
      secrets = await backend.setSecret(name, clear ? '' : secretInput[name]);
      secretInput[name] = '';
      toast(clear ? 'Removed' : 'Saved securely');
      if (name === 'client_secret') onauthchange();
    } catch (e: any) { toast(String(e)); }
  }
  async function pickSoloist() {
    const path = await open({ multiple: false, filters: [{ name: 'Spotify Soloist', extensions: ['exe', ''] }] });
    if (typeof path === 'string') { await save({ soloist_path: path }, false); soloist = await backend.soloistStatus(); }
  }
  async function setEngine(engine: Settings['engine']) {
    await save({ engine });
    if (engine === 'librespot') {
      await backend.soloistStop().catch(() => {});
      if (player.remote?.soloist) await player.useDevice(null);
      if (auth?.playback && !auth.engineReady) { try { await player.startEngine(); onauthchange(); } catch (e) { toast(String(e)); } }
    }
  }
  async function startSoloist() {
    await save({ soloist_device_name: deviceName.trim() || 'Spotidwid' });
    await player.useSoloist();
    soloist = await backend.soloistStatus();
  }
  async function stopSoloist() {
    if (player.remote?.soloist) await player.useDevice(null).catch(() => {});
    soloist = await backend.soloistStop();
  }
  async function clearCache(waveforms: boolean) {
    const freed = await backend.clearCache(waveforms);
    toast(`Freed ${(freed / 1048576).toFixed(0)} MB`);
    info = await backend.appInfo();
  }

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
  const sections: [string, string][] = [
    ['account', 'Account'], ['engine', 'Playback'], ['appearance', 'Appearance'], ['audio', 'Audio & EQ'],
    ['lyrics', 'Lyrics'], ['behaviour', 'Behaviour'], ['storage', 'Storage'], ['keys', 'Shortcuts'],
  ];
  let active = $state('account');
  let root: HTMLElement;
  function jump(id: string) {
    active = id;
    root.querySelector(`#set-${id}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }
  onMount(() => {
    const scroller = root.closest('.scroll') ?? document;
    const spy = () => {
      let best = sections[0][0];
      for (const [id] of sections) {
        const el = root.querySelector(`#set-${id}`);
        if (el && el.getBoundingClientRect().top < 160) best = id;
      }
      active = best;
    };
    scroller.addEventListener('scroll', spy, { passive: true });
    return () => scroller.removeEventListener('scroll', spy);
  });
  const shortcuts: [string, string][] = [
    ['Space', 'Play or pause'], ['Ctrl → / Ctrl ←', 'Next or previous song'], ['Shift → / Shift ←', 'Skip forward or back 10 s'],
    ['Ctrl ↑ / Ctrl ↓', 'Volume up or down'], ['Ctrl Shift M', 'Mute'], ['Ctrl K or Ctrl L', 'Search'], ['Ctrl S', 'Shuffle'], ['Ctrl R', 'Repeat'],
    ['Ctrl Shift Q', 'Queue'], ['Ctrl Shift L', 'Lyrics'], ['Ctrl M', 'Mini player (skins)'], ['Ctrl Shift F', 'Full-screen now playing'],
    ['Alt ← / Alt →', 'Back or forward'], ['Ctrl ,', 'Settings'], ['Media keys', 'Work even when the app is in the background'],
  ];
</script>

<div class="page-pad settings" bind:this={root}>
  <h1>Settings</h1>
  <div class="layout">
  <nav class="snav" aria-label="Settings sections" use:glide>
    {#each sections as [id, label]}<button class:on={active === id} onclick={() => jump(id)}>{label}</button>{/each}
  </nav>
  <div class="sections">

  <section class="glass box" id="set-account">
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
    <details class="adv">
      <summary>Client Secret (optional)</summary>
      <p class="dim small">Spotidwid signs in with PKCE, which doesn't need your app's Client Secret. Only add it if your app is set up to require one. It is stored in Windows Credential Manager (or read from <code>SPOTIDWID_CLIENT_SECRET</code> in a <code>.env</code> file) and never shown again or saved in settings.json.</p>
      <div class="row">
        <input class="field mono" type="password" autocomplete="off" placeholder={secrets.client_secret ? '•••••••• (saved)' : 'Client Secret'} bind:value={secretInput.client_secret} spellcheck="false" />
        <button class="pill" disabled={!secretInput.client_secret.trim()} onclick={() => saveSecret('client_secret')}>Save</button>
        {#if secrets.client_secret === 'keyring'}<button class="pill" onclick={() => saveSecret('client_secret', true)}>Remove</button>{/if}
      </div>
      <p class="dim small">{where(secrets.client_secret)}</p>
    </details>
    <div class="row status">
      <span class:ok={auth?.web}>{auth?.web ? '✓ Library connected' : 'Library not connected'}</span>
      <button class="pill" disabled={busy || !auth?.clientIdValid} onclick={() => signIn('web')}>{auth?.web ? 'Sign in again' : 'Sign in'}</button>
    </div>
    <div class="row status">
      <span class:ok={auth?.playback}>{auth?.playback ? '✓ Playback on this computer' : 'Playback on this computer not set up'}</span>
      <button class="pill" disabled={busy} onclick={() => signIn('playback')}>{auth?.playback ? 'Sign in again' : 'Set up playback'}</button>
    </div>
    <p class="dim small">Playback needs Spotify Premium. Sign-ins are kept in Windows Credential Manager, never in plain files.</p>
    {#if auth?.web || auth?.playback}<HoldButton class="danger" onconfirm={signOut}>Sign out of everything</HoldButton>{/if}
  </section>

  <section class="glass box" id="set-engine">
    <h2>Playback engine</h2>
    <label class="row"><span>Play music with</span>
      <span class="seg" use:glide>
        <button class:on={s.engine === 'librespot'} onclick={() => setEngine('librespot')}>Built-in player</button>
        <button class:on={s.engine === 'soloist'} onclick={() => setEngine('soloist')}>Spotify Soloist</button>
      </span>
    </label>
    {#if s.engine === 'librespot'}
      <p class="dim small">The built-in player (librespot) streams at up to 320 kbps, draws the live waveform and spectrum, and lets you edit the whole queue.</p>
    {:else}
      <p class="dim small">Spotify Soloist is Spotify's own Spotify Connect player for desktops. Spotidwid starts it in the background and plays to it like any other device, so the waveform, spectrum and queue reordering aren't available with it. Download Soloist from Spotify for Developers and create a Soloist API key there (needs Premium).</p>
      <label class="row"><span>soloist.exe</span>
        <span class="row tight">
          <span class="dim small ellipsis wide" title={soloist?.binary ?? ''}>{soloist?.binary ?? (s.soloist_path ? 'File not found' : 'Not found next to Spotidwid or on PATH')}</span>
          <button class="pill" onclick={pickSoloist}>Choose…</button>
          {#if s.soloist_path}<button class="pill" onclick={async () => { await save({ soloist_path: '' }); soloist = await backend.soloistStatus(); }}>Reset</button>{/if}
        </span>
      </label>
      <label class="row"><span>Device name</span><input class="field narrow" bind:value={deviceName} maxlength="60" onchange={() => save({ soloist_device_name: deviceName.trim() || 'Spotidwid' })} /></label>
      <div class="row">
        <span>Soloist API key</span>
        <span class="row tight">
          <input class="field mono narrow" type="password" autocomplete="off" placeholder={secrets.soloist_api_key ? '•••••••• (saved)' : 'Paste your API key'} bind:value={secretInput.soloist_api_key} spellcheck="false" />
          <button class="pill" disabled={!secretInput.soloist_api_key.trim()} onclick={() => saveSecret('soloist_api_key')}>Save</button>
          {#if secrets.soloist_api_key === 'keyring'}<button class="pill" onclick={() => saveSecret('soloist_api_key', true)}>Remove</button>{/if}
        </span>
      </div>
      <p class="dim small">{where(secrets.soloist_api_key)}. You can also put <code>SOLOIST_API_KEY=...</code> in a <code>.env</code> file next to Spotidwid.exe. The key is never written to settings.json or shown in the log.</p>
      <div class="row status">
        <span class:ok={soloist?.running}>{soloist?.running ? `✓ Soloist is running as “${soloist.deviceName}”` : soloist?.error ?? 'Soloist is not running'}</span>
        <span class="row tight">
          {#if soloist?.running}<button class="pill" onclick={stopSoloist}>Stop</button>{/if}
          <button class="pill primary" disabled={player.soloistStarting || !soloist?.binary || !secrets.soloist_api_key} onclick={startSoloist}>{player.soloistStarting ? 'Starting…' : soloist?.running ? 'Play here' : 'Start Soloist'}</button>
        </span>
      </div>
      {#if soloist?.log.length}
        <details class="adv"><summary>Soloist log</summary><pre class="log">{soloist.log.join('\n')}</pre></details>
      {/if}
      <p class="dim small">First time? Once Soloist is running, open Spotify on your phone, tap the devices button and choose “{deviceName || 'Spotidwid'}” once to pair it with your account. After that Spotidwid switches to it by itself.</p>
    {/if}
  </section>

  <section class="glass box" id="set-appearance">
    <h2>Appearance</h2>
    <p class="dim small">Pick a theme to start from, then make it yours. Changes apply as you go.</p>
    <AppearanceSettings {s} {save} />
  </section>

  <section class="glass box" id="set-audio">
    <h2>Audio &amp; equalizer</h2>
    <label class="row"><span>Streaming quality</span>
      <span class="seg" use:glide>{#each [[96, 'Normal'], [160, 'High'], [320, 'Very high']] as [v, l]}<button class:on={s.bitrate === v} onclick={() => save({ bitrate: v as number })}>{l} · {v} kbps</button>{/each}</span>
    </label>
    <label class="row"><span>Volume normalisation</span><input type="checkbox" class="switch" checked={s.normalisation} onchange={(e) => save({ normalisation: e.currentTarget.checked })} /></label>
    <label class="row"><span>Gapless playback</span><input type="checkbox" class="switch" checked={s.gapless} onchange={(e) => save({ gapless: e.currentTarget.checked })} /></label>
    {#if audioChanged || auth?.engineReady}
      <button class="pill" disabled={busy || !auth?.playback} onclick={restartEngine}>Apply audio changes</button>
    {/if}
    <p class="dim small">320 kbps Ogg Vorbis is the best quality Spotify streams to third-party players. Spotify's lossless tier only plays in Spotify's own apps.</p>
    <div class="eq-wrap"><Equalizer /></div>
    {#if s.engine === 'soloist'}<p class="dim small">The equalizer works on the built-in player only; Soloist plays its own audio.</p>{/if}
  </section>

  <section class="glass box" id="set-lyrics">
    <h2>Lyrics</h2>
    <label class="row"><span>Lyrics source</span>
      <span class="seg" use:glide>{#each [['auto', 'Spotify, then LRCLIB'], ['spotify', 'Spotify'], ['lrclib', 'LRCLIB'], ['off', 'Off']] as [v, l]}<button class:on={s.lyrics_source === v} onclick={() => save({ lyrics_source: v as Settings['lyrics_source'] })}>{l}</button>{/each}</span>
    </label>
    <p class="dim small">Spotify's lyrics need the built-in player to be signed in. LRCLIB is a free, open lyrics database.</p>
  </section>

  <section class="glass box" id="set-behaviour">
    <h2>Behaviour</h2>
    <label class="row"><span>Start on</span>
      <span class="seg" use:glide>{#each [['home', 'Home'], ['library', 'Library'], ['liked', 'Liked Songs'], ['last', 'Last page']] as [v, l]}<button class:on={s.start_page === v} onclick={() => save({ start_page: v as Settings['start_page'] })}>{l}</button>{/each}</span>
    </label>
    <label class="row"><span>Close button keeps Spotidwid playing in the tray</span><input type="checkbox" class="switch" checked={s.close_to_tray} onchange={(e) => save({ close_to_tray: e.currentTarget.checked })} /></label>
    <label class="row"><span>Notify me when the song changes (while in the background)</span><input type="checkbox" class="switch" checked={s.notifications} onchange={(e) => save({ notifications: e.currentTarget.checked })} /></label>
    <p class="dim small">The tray icon has play, pause, next and previous. Spotidwid also shows up in the Windows media overlay (volume flyout and lock screen), so media keys and headset buttons work too.</p>
    {#if s.close_to_tray}<button class="pill quit" onclick={() => backend.quit()}>Quit Spotidwid now</button>{/if}
  </section>

  <section class="glass box" id="set-storage">
    <h2>Storage</h2>
    <div class="row"><span>Downloaded audio and waveforms</span><span class="dim">{info ? `${(info.cacheBytes / 1048576).toFixed(0)} MB of up to 2 GB` : '…'}</span></div>
    <div class="row tight left">
      <button class="pill" onclick={() => clearCache(false)}>Clear audio cache</button>
      <HoldButton onconfirm={() => clearCache(true)}>Clear audio and waveforms</HoldButton>
    </div>
    {#if info}
      <p class="dim small">Settings: <code>{info.configDir}</code><br />Cache: <code>{info.cacheDir}</code></p>
    {/if}
  </section>

  <section class="glass box" id="set-keys">
    <h2>Keyboard shortcuts</h2>
    <div class="keys">{#each shortcuts as [k, d]}<span class="kbd">{k}</span><span class="dim">{d}</span>{/each}</div>
  </section>

  <p class="dim small">Spotidwid {info?.version ?? ''} · a personal project, not made by or affiliated with Spotify or Apple.</p>
  </div>
  </div>
</div>

<style>
  .settings { max-width: 1080px; container-type: inline-size; }
  .layout { display: grid; grid-template-columns: 180px minmax(0, 1fr); gap: 24px; align-items: start; }
  .snav { position: sticky; top: 12px; display: flex; flex-direction: column; gap: 2px; }
  .snav button { text-align: left; padding: 9px 14px; border-radius: var(--radius-sm); color: var(--text-dim); font-size: 14px; font-weight: 600; transition: background .15s, color .15s; }
  .snav button:hover { background: var(--surface-hover); color: var(--text); }
  .snav button.on { background: color-mix(in srgb, var(--accent) 18%, transparent); color: var(--text); box-shadow: inset 3px 0 0 var(--accent); }
  .sections { min-width: 0; }
  .sections > section { scroll-margin-top: 12px; }
  .eq-wrap { border-top: 1px solid var(--border); padding-top: 14px; }
  @container (max-width: 860px) {
    .layout { grid-template-columns: 1fr; gap: 14px; }
    .snav { position: sticky; top: 0; z-index: 3; flex-direction: row; gap: 4px; overflow-x: auto; scrollbar-width: none; padding: 6px; border-radius: 999px; background: var(--surface-strong); backdrop-filter: blur(var(--blur)); -webkit-backdrop-filter: blur(var(--blur)); }
    .snav button { white-space: nowrap; border-radius: 999px; padding: 7px 14px; }
    .snav button.on { box-shadow: none; background: var(--accent); color: var(--accent-text); }
    .sections > section { scroll-margin-top: 64px; }
  }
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
  :global(.danger) { align-self: flex-start; color: #ff6b6b; }
  .quit { align-self: flex-start; }
  .row.left { justify-content: flex-start; }
  .narrow { width: 260px; flex: none !important; }
  .wide { max-width: 320px; }
  .adv summary { cursor: pointer; font-size: 14px; color: var(--text-dim); }
  .adv[open] { display: flex; flex-direction: column; gap: 10px; }
  .log { max-height: 220px; overflow: auto; font: 12px ui-monospace, Consolas, monospace; background: var(--surface-hover); padding: 10px; border-radius: 8px; white-space: pre-wrap; margin: 0; }
  .keys { display: grid; grid-template-columns: max-content 1fr; gap: 8px 16px; align-items: center; font-size: 14px; }
</style>
