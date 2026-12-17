<script lang="ts">
  import { glide } from '../lib/motion';
  import Skeleton from '../components/Skeleton.svelte';
  import TrackList from '../components/TrackList.svelte';
  import Card from '../components/Card.svelte';
  import { ui, toast } from '../lib/ui.svelte';
  import { spotify, img, toItem } from '../lib/spotify';
  import type { QueueItem } from '../lib/types';

  type Range = 'short_term' | 'medium_term' | 'long_term';
  let range = $state<Range>('short_term');
  let tracks = $state<QueueItem[]>([]);
  let artists = $state<any[]>([]);
  let loading = $state(true);
  const labels: [Range, string][] = [['short_term', 'Last 4 weeks'], ['medium_term', 'Last 6 months'], ['long_term', 'Last year']];

  $effect(() => {
    const r = range;
    loading = true;
    Promise.all([spotify.topTracks(r, 50), spotify.topArtists(r, 50)])
      .then(([t, a]: any[]) => { if (r !== range) return; tracks = (t.items ?? []).map((x: any) => toItem(x)).filter(Boolean); artists = a.items ?? []; })
      .catch((e) => toast(e.message))
      .finally(() => (loading = false));
  });
  const name = $derived(labels.find(([r]) => r === range)?.[1] ?? '');
</script>

<div class="page-pad">
  <h1 class="h">Your top music</h1>
  <div class="chips" use:glide>{#each labels as [r, l]}<button class="chip" class:on={range === r} onclick={() => (range = r)}>{l}</button>{/each}</div>
  {#if loading}<Skeleton kind="list" />{/if}
  {#if artists.length}
    <h2 class="section-title">Top artists · {name}</h2>
    <div class="grid">{#each artists.slice(0, 12) as a, i (a.id)}<Card round image={img(a.images)} title={`${i + 1}. ${a.name}`} subtitle="Artist" onopen={() => ui.go({ name: 'artist', id: a.id })} />{/each}</div>
  {/if}
  {#if tracks.length}
    <h2 class="section-title">Top songs · {name}</h2>
    <TrackList {tracks} contextName={`Your top songs · ${name}`} />
  {/if}
  {#if !loading && !tracks.length && !artists.length}<p class="dim">Spotify doesn't have enough listening history yet for this period.</p>{/if}
</div>

<style>
  .h { font: 700 32px var(--font-display); margin: 8px 0 14px; }
  .chips { display: inline-flex; gap: 2px; }
</style>
