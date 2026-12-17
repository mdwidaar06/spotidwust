<script lang="ts">
  let { onclose }: { onclose: () => void } = $props();
  const groups: [string, [string, string][]][] = [
    ['Playback', [['Space', 'Play or pause'], ['Ctrl →', 'Next song'], ['Ctrl ←', 'Previous song'], ['Shift → / ←', 'Skip 10 seconds'], ['Ctrl ↑ / ↓', 'Volume'], ['Ctrl Shift M', 'Mute'], ['Ctrl S', 'Shuffle'], ['Ctrl R', 'Repeat']]],
    ['Navigation', [['Ctrl K or Ctrl L', 'Search'], ['Alt ← / →', 'Back or forward'], ['Ctrl ,', 'Settings'], ['Ctrl B', 'Collapse Your Library']]],
    ['Views', [['Ctrl Shift Q', 'Queue'], ['Ctrl Shift L', 'Lyrics'], ['Ctrl Shift F', 'Full-screen Now Playing'], ['Ctrl M', 'Winamp mini player'], ['?', 'This list'], ['Esc', 'Close']]],
  ];
</script>

<div class="scrim" role="presentation" onclick={onclose}></div>
<div class="sheet glass frost" role="dialog" aria-label="Keyboard shortcuts">
  <header><h2>Keyboard shortcuts</h2><button class="pill" onclick={onclose}>Close</button></header>
  <div class="cols">
    {#each groups as [title, keys]}
      <section>
        <h3>{title}</h3>
        {#each keys as [k, d]}<div class="row"><span class="dim">{d}</span><span class="keys">{#each k.split(' ') as part}{#if part === 'or' || part === '/'}<span class="dim sep">{part}</span>{:else}<kbd>{part}</kbd>{/if}{/each}</span></div>{/each}
      </section>
    {/each}
  </div>
  <p class="dim foot">Media keys, headset buttons and the Windows media overlay work even when Spotidwid is in the background.</p>
</div>

<style>
  .scrim { position: fixed; inset: 0; background: rgba(0, 0, 0, .45); z-index: 95; animation: fade .2s both; }
  .sheet { position: fixed; z-index: 96; left: 50%; top: 50%; transform: translate(-50%, -50%); width: min(920px, 92vw); max-height: 86vh; overflow: auto; padding: 26px 30px; background: var(--surface-strong); animation: pop .28s cubic-bezier(.2, .9, .3, 1.2) both; }
  header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 14px; }
  h2 { margin: 0; font: 700 26px var(--font-display); }
  h3 { margin: 0 0 10px; font-size: 13px; text-transform: uppercase; letter-spacing: .08em; color: var(--accent); }
  .cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 28px; }
  .row { display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 7px 0; border-bottom: 1px solid var(--border); font-size: 14px; }
  .keys { display: flex; gap: 4px; align-items: center; flex: none; }
  kbd { font: 600 12px ui-monospace, Consolas, monospace; padding: 3px 8px; border-radius: 6px; background: var(--surface-active); border: 1px solid var(--border); border-bottom-width: 2px; }
  .sep { font-size: 12px; }
  .foot { margin: 18px 0 0; font-size: 13px; }
  @keyframes fade { from { opacity: 0; } }
  @keyframes pop { from { opacity: 0; transform: translate(-50%, -46%) scale(.97); } }
</style>
