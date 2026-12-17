<script lang="ts">
  // Icons from Lucide (ISC licence, lucide.dev): one consistent, rounded set.
  // `fill` gives the solid look used for the transport controls.
  import {
    Play, Pause, SkipForward, SkipBack, Shuffle, Repeat, Heart, Plus, Check, Search, House, LibraryBig, ListMusic,
    MicVocal, MonitorSpeaker, Volume2, Volume1, VolumeX, Settings, ChevronLeft, ChevronRight, X, Minus, Square, Ellipsis,
    PictureInPicture2, Maximize2, Clock, Trash2, GripVertical, Music, AudioLines, Palette, User, Link, Disc3, Speaker,
    Laptop, Smartphone, Pencil, ChevronDown, Moon, Podcast, ChartColumn,
    type IconNode,
  } from 'lucide';

  let { name, size = 20, fill = false, stroke }: { name: string; size?: number; fill?: boolean; stroke?: number } = $props();

  const icons: Record<string, IconNode> = {
    play: Play, pause: Pause, next: SkipForward, prev: SkipBack, shuffle: Shuffle, repeat: Repeat, heart: Heart,
    plus: Plus, check: Check, search: Search, home: House, library: LibraryBig, queue: ListMusic, lyrics: MicVocal,
    devices: MonitorSpeaker, volume: Volume2, volumeLow: Volume1, mute: VolumeX, settings: Settings, back: ChevronLeft,
    forward: ChevronRight, close: X, minimize: Minus, maximize: Square, more: Ellipsis, mini: PictureInPicture2,
    expand: Maximize2, clock: Clock, trash: Trash2, drag: GripVertical, music: Music, wave: AudioLines, palette: Palette,
    user: User, link: Link, album: Disc3, speaker: Speaker, computer: Laptop, phone: Smartphone, edit: Pencil,
    'chevron-down': ChevronDown, moon: Moon, podcast: Podcast, chart: ChartColumn,
  };
  const node = $derived(icons[name] ?? Music);
  // Thinner strokes at large sizes look more refined; solid icons keep a hairline
  // stroke so their corners stay round.
  const width = $derived(stroke ?? (fill ? 1.5 : size >= 28 ? 1.6 : 2));
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={fill ? 'currentColor' : 'none'}
  stroke="currentColor"
  stroke-width={width}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  class="icon"
>
  {#each node as [tag, attrs], i (i)}<svelte:element this={tag} xmlns="http://www.w3.org/2000/svg" {...attrs} />{/each}
</svg>

<style>
  .icon { flex: none; display: block; }
</style>
