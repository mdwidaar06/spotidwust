<script lang="ts">
  import { glide } from '../lib/motion';
  import Skeleton from '../components/Skeleton.svelte';
  import CollectionHeader from '../components/CollectionHeader.svelte';
  import EpisodeList from '../components/EpisodeList.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../lib/ui.svelte';
  import { player } from '../lib/player.svelte';
  import { spotify, img, toItem } from '../lib/spotify';
  import { writeText } from '../lib/clipboard';

  let { id }: { id: string } = $props();
  let show = $state<any>(null);
  let episodes = $state<any[]>([]);
  let loading = $state(true);
  let saved = $state(false);
  let order = $state<'newest' | 'oldest'>('newest');
  let filter = $state('');
  let expanded = $state(false);

  $effect(() => {
    const current = id;
    show = null; episodes = []; loading = true;
    (async () => {
      try {
        const s = await spotify.show(current);
        if (current !== id) return;
        show = s;
        episodes = (await spotify.showEpisodes(current)).filter(Boolean);
      } catch (e: any) { toast(e.message); }
      loading = false;
    })();
    spotify.containsShows([current]).then((r) => (saved = !!r[0])).catch(() => {});
  });

  const plain = (html: string) => new DOMParser().parseFromString(html ?? '', 'text/html').body.textContent ?? '';
  const sorted = $derived(order === 'newest' ? episodes : [...episodes].reverse());
  const shown = $derived(filter ? sorted.filter((e) => (e.name + ' ' + e.description).toLowerCase().includes(filter.toLowerCase())) : sorted);
  const isThis = $derived(!!show && player.queue.contextUri === show.uri);

  async function toggleSave() {
    try { if (saved) await spotify.removeShows([id]); else await spotify.saveShows([id]); saved = !saved; toast(saved ? 'Following this podcast' : 'Unfollowed'); } catch (e: any) { toast(e.message); }
  }
  function playLatest() {
    if (isThis) return player.toggle();
    const items = sorted.map((e) => toItem({ ...e, type: 'episode' }, show)).filter(Boolean) as any[];
    player.playItems(items, 0, show.name, show.uri);
  }
</script>

{#if show}
  <CollectionHeader image={img(show.images, 640)} kind="Podcast" title={show.name} meta={`${show.publisher}${show.total_episodes ? ` · ${show.total_episodes} episodes` : ''}`} onplay={playLatest} playing={isThis && player.playing}>
    {#snippet actions()}
      <button class="pill" class:on={saved} onclick={toggleSave}>{saved ? 'Following' : 'Follow'}</button>
      <button class="icon-btn" aria-label="Copy link" title="Copy link" onclick={() => { writeText(`https://open.spotify.com/show/${id}`); toast('Link copied'); }}><Icon name="link" /></button>
      <input class="field filter" placeholder="Find an episode" bind:value={filter} />
    {/snippet}
  </CollectionHeader>
  <div class="page-pad cols" style="padding-top:0">
    <section>
      <div class="head">
        <h2 class="section-title">All episodes</h2>
        <span class="seg" use:glide>
          <button class:on={order === 'newest'} onclick={() => (order = 'newest')}>Newest</button>
          <button class:on={order === 'oldest'} onclick={() => (order = 'oldest')}>Oldest</button>
        </span>
      </div>
      {#if loading}<p class="dim">Loading episodes…</p>{/if}
      <EpisodeList episodes={shown} {show} contextName={show.name} contextUri={show.uri} />
    </section>
    <aside class="about glass">
      <h3>About</h3>
      <p class:clamp={!expanded}>{plain(show.html_description ?? show.description)}</p>
      <button class="link dim" onclick={() => (expanded = !expanded)}>{expanded ? 'Show less' : 'Show more'}</button>
    </aside>
  </div>
{:else if loading}
  <div class="page-pad"><Skeleton /></div>
{/if}

<style>
  .cols { display: grid; grid-template-columns: 1fr minmax(240px, 320px); gap: 24px; align-items: start; }
  .head { display: flex; align-items: center; justify-content: space-between; }
  .filter { width: 220px; margin-left: auto; padding: 7px 12px; font-size: 13px; }
  .about { padding: 18px 20px; position: sticky; top: 16px; }
  .about h3 { margin: 0 0 10px; }
  .about p { font-size: 14px; line-height: 1.55; margin: 0 0 8px; white-space: pre-line; }
  .clamp { display: -webkit-box; -webkit-line-clamp: 8; line-clamp: 8; -webkit-box-orient: vertical; overflow: hidden; }
  .link { font-weight: 600; font-size: 13px; }
  .seg { display: inline-flex; background: var(--surface-hover); border-radius: 999px; padding: 3px; }
  .seg button { padding: 5px 12px; border-radius: 999px; font-size: 13px; color: var(--text-dim); }
  .seg button.on { background: var(--accent); color: var(--accent-text); }
  @media (max-width: 1100px) { .cols { grid-template-columns: 1fr; } .about { position: static; } }
</style>
