<script lang="ts">
  import { untrack } from 'svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import { backend } from '../lib/backend';
  import { ui, toast } from '../lib/ui.svelte';
  import { writeText as copyText } from '../lib/clipboard';
  import type { AuthStatus, Settings } from '../lib/types';

  let { auth, ondone }: { auth: AuthStatus | null; ondone: () => void } = $props();
  let clientId = $state(untrack(() => auth?.clientId ?? ''));
  let busy = $state(false);
  const redirect = $derived(auth?.redirectUri ?? 'http://127.0.0.1:8989/login');

  async function go() {
    busy = true;
    try {
      const settings = { ...(ui.settings as Settings), client_id: clientId.trim() };
      await backend.saveSettings(settings);
      ui.settings = settings;
      await backend.signIn('web');
      ondone();
    } catch (e: any) { toast(String(e)); }
    busy = false;
  }
</script>

<div class="onboard" data-tauri-drag-region>
  <div class="card glass">
    <img src="/logo.svg" alt="" width="72" height="72" />
    <h1>Welcome to Spotidwid</h1>
    <p class="dim">Connect your own Spotify developer app once. It takes about two minutes.</p>
    <ol>
      <li>Open the <button class="link" onclick={() => openUrl('https://developer.spotify.com/dashboard')}>Spotify developer dashboard</button> and press <b>Create app</b>.</li>
      <li>Under Redirect URIs, add <code>{redirect}</code> <button class="link" onclick={() => copyText(redirect)}>Copy</button></li>
      <li>Tick <b>Web API</b>, save, open the app's settings and copy its <b>Client ID</b>.</li>
      <li>Paste it below. Spotidwid stores it on this computer only.</li>
    </ol>
    <input class="field" placeholder="Client ID" bind:value={clientId} spellcheck="false" />
    <button class="pill primary" disabled={busy || !/^[0-9a-fA-F]{32}$/.test(clientId.trim())} onclick={go}>{busy ? 'Waiting for the browser…' : 'Sign in with Spotify'}</button>
    <p class="dim small">Your browser opens Spotify's sign-in page. After you agree, come back here.</p>
  </div>
</div>

<style>
  .onboard { position: absolute; inset: 0; display: grid; place-items: center; padding: 24px; }
  .card { width: min(560px, 100%); padding: 32px 36px; display: flex; flex-direction: column; gap: 14px; align-items: stretch; }
  .card img { align-self: center; }
  h1 { margin: 0; text-align: center; font: 700 28px var(--font-display); }
  p { margin: 0; text-align: center; }
  ol { margin: 0; padding-left: 20px; line-height: 1.9; font-size: 14px; }
  code { font-family: ui-monospace, Consolas, monospace; background: var(--surface-hover); padding: 2px 6px; border-radius: 6px; user-select: all; }
  .link { color: var(--accent); font-weight: 600; }
  .primary { background: var(--accent); color: var(--accent-text); justify-content: center; padding: 12px; font-weight: 700; }
  .small { font-size: 12.5px; }
</style>
