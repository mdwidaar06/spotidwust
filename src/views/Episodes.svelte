<script lang="ts">
  import CollectionHeader from '../components/CollectionHeader.svelte';
  import EpisodeList from '../components/EpisodeList.svelte';
  import { toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, toItem } from '../lib/spotify';

  let episodes = $state<any[]>([]);
  let loading = $state(true);
  const uri = 'spotify:user:me:collection:your-episodes';
  $effect(() => {
    spotify.savedEpisodes().then((r) => (episodes = r.map((x: any) => x.episode ?? x.item).filter(Boolean))).catch((e) => toast(e.message)).finally(() => (loading = false));
  });
  const isThis = $derived(player.queue.contextUri === uri);
  function play() {
    if (isThis) return player.toggle();
    player.playItems(episodes.map((e) => toItem({ ...e, type: 'episode' })).filter(Boolean) as any[], 0, 'Your Episodes', uri);
  }
</script>

<CollectionHeader image={null} kind="Playlist" title="Your Episodes" meta={`${episodes.length} episodes`} onplay={play} playing={isThis && player.playing} />
<div class="page-pad" style="padding-top:0">
  {#if loading}<p class="dim">Loading your episodes…</p>
  {:else if !episodes.length}<p class="dim">Episodes you save show up here. Right-click an episode and choose “Save to Your Episodes”.</p>{/if}
  <EpisodeList {episodes} contextName="Your Episodes" contextUri={uri} showShow />
</div>
