<script lang="ts">
  // Shimmering placeholder shown while a page loads.
  let { kind = 'page', rows = 8 }: { kind?: 'page' | 'list' | 'grid'; rows?: number } = $props();
</script>

<div class="sk" aria-busy="true" aria-label="Loading">
  {#if kind === 'page'}
    <div class="hero">
      <div class="skeleton art"></div>
      <div class="lines"><div class="skeleton l1"></div><div class="skeleton l2"></div><div class="skeleton l3"></div></div>
    </div>
  {/if}
  {#if kind === 'grid'}
    <div class="grid">{#each Array(rows) as _, i (i)}<div class="cell"><div class="skeleton sq"></div><div class="skeleton t"></div><div class="skeleton s"></div></div>{/each}</div>
  {:else}
    {#each Array(rows) as _, i (i)}
      <div class="row" style={`opacity:${1 - i / (rows + 2)}`}><div class="skeleton thumb"></div><div class="col"><div class="skeleton t" style={`width:${40 + ((i * 37) % 35)}%`}></div><div class="skeleton s"></div></div><div class="skeleton d"></div></div>
    {/each}
  {/if}
</div>

<style>
  .sk { display: flex; flex-direction: column; gap: 10px; }
  .hero { display: flex; gap: 24px; align-items: flex-end; padding: 8px 0 24px; }
  .art { width: 200px; height: 200px; border-radius: var(--radius); flex: none; }
  .lines { display: flex; flex-direction: column; gap: 12px; flex: 1; }
  .l1 { height: 14px; width: 80px; } .l2 { height: 44px; width: 60%; } .l3 { height: 14px; width: 35%; }
  .row { display: flex; align-items: center; gap: 12px; height: var(--row-h, 56px); }
  .thumb { width: 40px; height: 40px; flex: none; }
  .col { flex: 1; display: flex; flex-direction: column; gap: 7px; }
  .t { height: 12px; } .s { height: 10px; width: 25%; }
  .d { width: 36px; height: 10px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 18px; }
  .cell { display: flex; flex-direction: column; gap: 8px; }
  .sq { aspect-ratio: 1; border-radius: var(--radius-sm); }
  .cell .t { width: 80%; } .cell .s { width: 50%; }
</style>
