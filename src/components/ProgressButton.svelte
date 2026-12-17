<script lang="ts">
  // Button to progress: the button morphs into a spinner while the work runs,
  // then into a tick (peak-end: a small, satisfying finish), then back.
  import type { Snippet } from 'svelte';
  let { run, children, class: cls = '', disabled = false, title }: { run: () => Promise<unknown>; children: Snippet; class?: string; disabled?: boolean; title?: string } = $props();
  let phase = $state<'idle' | 'busy' | 'done' | 'error'>('idle');
  async function click() {
    if (phase !== 'idle') return;
    phase = 'busy';
    try { await run(); phase = 'done'; } catch { phase = 'error'; }
    setTimeout(() => (phase = 'idle'), 1300);
  }
</script>

<button class="pbtn {cls}" data-phase={phase} {title} disabled={disabled || phase === 'busy'} onclick={click} aria-busy={phase === 'busy'}>
  <span class="content">{@render children()}</span>
  <span class="state" aria-hidden="true">
    {#if phase === 'busy'}<svg viewBox="0 0 24 24" class="spin"><circle cx="12" cy="12" r="9" /></svg>
    {:else if phase === 'done'}<svg viewBox="0 0 24 24" class="tick"><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>
    {:else if phase === 'error'}<svg viewBox="0 0 24 24" class="tick"><path d="M7 7l10 10M17 7L7 17" /></svg>{/if}
  </span>
</button>

<style>
  .pbtn { position: relative; display: inline-grid; place-items: center; overflow: hidden; transition: width var(--dur-4) var(--ease-spring), background var(--dur-2), color var(--dur-2), scale var(--dur-3) var(--ease-spring), padding var(--dur-4) var(--ease-spring); }
  .pbtn:active { scale: .95; transition-duration: 60ms; }
  .content, .state { grid-area: 1 / 1; display: inline-flex; align-items: center; gap: 6px; transition: opacity var(--dur-2), translate var(--dur-3) var(--ease-spring), filter var(--dur-2); }
  .pbtn:not([data-phase='idle']) .content { opacity: 0; translate: 0 -8px; filter: blur(2px); }
  .state svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 2.4; stroke-linecap: round; stroke-linejoin: round; }
  .spin { animation: rot .8s linear infinite; }
  .spin circle { stroke-dasharray: 40 60; }
  .tick path { stroke-dasharray: 24; stroke-dashoffset: 24; animation: draw var(--dur-3) var(--ease-out) forwards; }
  .pbtn[data-phase='done'] { background: var(--accent) !important; color: var(--accent-text) !important; }
  .pbtn[data-phase='error'] { background: #e5484d !important; color: #fff !important; }
  @keyframes rot { to { rotate: 360deg; } }
  @keyframes draw { to { stroke-dashoffset: 0; } }
</style>
