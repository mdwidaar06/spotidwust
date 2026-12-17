<script lang="ts">
  import { backend } from '../lib/backend';
  import { ui, toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { EQ_PRESETS, FREQS, freqLabel, flatEq, responseDb } from '../lib/eq';
  import type { EqSettings } from '../lib/types';

  let eq = $state<EqSettings>(structuredClone($state.snapshot(ui.settings?.equalizer) ?? flatEq()));
  let timer: number | undefined;

  function push() {
    clearTimeout(timer);
    timer = window.setTimeout(async () => {
      try {
        const saved = await backend.setEqualizer($state.snapshot(eq) as EqSettings);
        if (ui.settings) ui.settings = { ...ui.settings, equalizer: saved };
      } catch (e: any) { toast(String(e)); }
    }, 60);
  }
  function setBand(i: number, v: number) {
    eq.bands[i] = Math.round(v * 2) / 2;
    eq.preset = 'custom';
    if (!eq.enabled) eq.enabled = true;
    push();
  }
  function usePreset(id: string) {
    const p = EQ_PRESETS.find((x) => x.id === id);
    if (!p) return;
    eq = { enabled: id !== 'flat' || eq.enabled, bands: [...p.bands], preamp: p.preamp ?? 0, preset: id };
    push();
  }

  // The response curve, log-frequency from 20 Hz to 20 kHz.
  const W = 600, H = 160;
  const x = (f: number) => (Math.log10(f / 20) / Math.log10(1000)) * W;
  const y = (db: number) => H / 2 - (Math.max(-15, Math.min(15, db)) / 15) * (H / 2 - 8);
  const curve = $derived.by(() => {
    const pts: string[] = [];
    for (let i = 0; i <= 120; i++) {
      const f = 20 * 1000 ** (i / 120);
      pts.push(`${x(f).toFixed(1)},${y(eq.enabled ? responseDb(eq.bands, eq.preamp, f) : 0).toFixed(1)}`);
    }
    return pts;
  });
  const area = $derived(`M0,${H / 2} L${curve.join(' L')} L${W},${H / 2} Z`);
  const peak = $derived(eq.enabled ? Math.max(...curve.map((p) => -((Number(p.split(',')[1]) - H / 2) / (H / 2 - 8)) * 15)) : 0);
</script>

<div class="eq" class:off={!eq.enabled}>
  <div class="top">
    <label class="row"><input type="checkbox" class="switch" bind:checked={eq.enabled} onchange={push} /> <b>Equalizer</b></label>
    <select class="field preset" value={eq.preset} onchange={(e) => usePreset(e.currentTarget.value)} aria-label="Preset">
      {#if eq.preset === 'custom'}<option value="custom">Custom</option>{/if}
      {#each EQ_PRESETS as p}<option value={p.id}>{p.name}</option>{/each}
    </select>
    <button class="pill" onclick={() => usePreset('flat')}>Reset</button>
  </div>

  <div class="stage">
    <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" class="curve" aria-hidden="true">
      <defs>
        <linearGradient id="eqfill" x1="0" x2="0" y1="0" y2="1">
          <stop offset="0" stop-color="var(--accent)" stop-opacity=".45" />
          <stop offset="1" stop-color="var(--accent)" stop-opacity="0" />
        </linearGradient>
      </defs>
      {#each [-12, -6, 0, 6, 12] as db}<line x1="0" x2={W} y1={y(db)} y2={y(db)} class:zero={db === 0} />{/each}
      <path d={area} fill="url(#eqfill)" />
      <polyline points={curve.join(' ')} fill="none" stroke="var(--accent)" stroke-width="2.5" vector-effect="non-scaling-stroke" stroke-linejoin="round" />
    </svg>
    <div class="sliders">
      {#each FREQS as f, i}
        <label class="band">
          <span class="db">{eq.bands[i] > 0 ? '+' : ''}{eq.bands[i]}</span>
          <input type="range" class="vrange" min="-12" max="12" step="0.5" value={eq.bands[i]} oninput={(e) => setBand(i, Number(e.currentTarget.value))} ondblclick={() => setBand(i, 0)} aria-label="{freqLabel(f)} Hz" />
          <span class="f">{freqLabel(f)}</span>
        </label>
      {/each}
    </div>
  </div>

  <div class="pre">
    <span>Preamp</span>
    <input type="range" class="range" min="-12" max="12" step="0.5" bind:value={eq.preamp} oninput={() => { eq.preset = eq.preset === 'flat' ? 'custom' : eq.preset; push(); }} />
    <span class="dim mono">{eq.preamp > 0 ? '+' : ''}{eq.preamp} dB</span>
  </div>
  <p class="dim small">
    {#if !player.isLocal || ui.settings?.engine === 'soloist'}The equalizer works on the built-in player only.{:else if peak > 1}Peaks reach +{peak.toFixed(1)} dB: lower the preamp to keep loud songs clean.{:else}Changes apply instantly. Double-click a slider to reset it.{/if}
  </p>
</div>

<style>
  .eq { display: flex; flex-direction: column; gap: 14px; }
  .top { display: flex; align-items: center; gap: 12px; }
  .row { display: flex; align-items: center; gap: 10px; margin-right: auto; }
  .preset { width: 180px; padding: 7px 12px; font-size: 13px; }
  .stage { position: relative; height: 230px; border-radius: var(--radius-sm); background: color-mix(in srgb, var(--surface-active) 60%, transparent); border: 1px solid var(--border); overflow: hidden; }
  .curve { position: absolute; left: 0; right: 0; top: 26px; width: 100%; height: 160px; transition: opacity .2s; }
  .curve line { stroke: var(--border); stroke-width: 1; vector-effect: non-scaling-stroke; }
  .curve line.zero { stroke: var(--text-faint); stroke-dasharray: 4 4; }
  .sliders { position: absolute; inset: 0; display: grid; grid-template-columns: repeat(10, 1fr); padding: 6px 4px; }
  .band { display: flex; flex-direction: column; align-items: center; gap: 4px; min-width: 0; }
  .db { font: 600 11px ui-monospace, Consolas, monospace; color: var(--text-dim); height: 14px; }
  .f { font-size: 11px; color: var(--text-dim); font-weight: 600; }
  .vrange { writing-mode: vertical-lr; direction: rtl; -webkit-appearance: slider-vertical; appearance: none; width: 28px; flex: 1; background: transparent; cursor: pointer; margin: 0; }
  .vrange::-webkit-slider-runnable-track { width: 4px; border-radius: 2px; background: color-mix(in srgb, var(--text) 18%, transparent); }
  .vrange::-webkit-slider-thumb { -webkit-appearance: none; width: 18px; height: 18px; border-radius: 50%; background: var(--accent); border: 2px solid #fff; box-shadow: 0 2px 8px rgba(0, 0, 0, .4); margin-left: -7px; }
  .off .curve, .off .vrange { opacity: .45; }
  .pre { display: grid; grid-template-columns: 70px 1fr 70px; align-items: center; gap: 12px; font-size: 14px; }
  .mono { font-family: ui-monospace, Consolas, monospace; text-align: right; font-size: 12px; }
  .small { font-size: 12.5px; margin: 0; }
</style>
