<script lang="ts">
  import { ui } from '../lib/ui.svelte';
</script>
<div class="toasts" aria-live="polite">
  {#each ui.toasts as t (t.id)}<div class="toast">{t.text}</div>{/each}
</div>
<style>
  .toasts { position: fixed; bottom: 110px; left: 50%; transform: translateX(-50%); display: flex; flex-direction: column; align-items: center; gap: 8px; z-index: 100; pointer-events: none; }
  .toast { background: #2e77d0; color: #fff; padding: 10px 18px; border-radius: 10px; font-size: 14px; box-shadow: var(--shadow); animation: up .2s ease-out; max-width: 520px; text-align: center; }
  :root[data-layout='glass'] .toast { background: var(--surface-strong); color: var(--text); backdrop-filter: var(--blur); border: 1px solid var(--border); border-radius: 999px; }
  @keyframes up { from { opacity: 0; transform: translateY(8px); } }
</style>
