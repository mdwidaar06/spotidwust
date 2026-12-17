# Spotidwid native (iced) — port status

Branch `native-iced`. The Tauri + Svelte app stays on `main` until this port catches up.

## Layout

```
Cargo.toml            workspace (crates/core, crates/app; src-tauri excluded)
crates/core           spotidwid-core: no UI code
  engine.rs sink.rs eq.rs analysis.rs queue.rs   playback, EQ, tap, waveform cache, queue (from src-tauri)
  auth.rs secrets.rs soloist.rs config.rs         PKCE sign-in, keyring secrets, Soloist, settings (from src-tauri)
  events.rs           callback the UI passes in (replaces Tauri's AppHandle/emit)
  service.rs          Core: the old Tauri commands as async methods
  web.rs              Spotify Web API, ported from src/lib/spotify.ts, with the Feb 2026 fallbacks
  lyrics.rs           Spotify lyrics, then LRCLIB
  color.rs            cover colour picker (port of color.ts)
crates/app            the iced interface (binary "spotidwid")
  app.rs              state, messages, update, subscriptions (redraw policy)
  gfx/glass.wgsl/.rs  backdrop + liquid glass shader (custom wgpu primitive)
  ui/                 springs, Lucide icons, theme, wheel-aware slider / waveform seek bar
  view/               window, title bar, sidebar, pages, player bar, virtualised track list
  platform/           single instance, tray (tray-icon), media overlay (souvlaki), media keys
                      (global-hotkey), notifications (notify-rust), reduced motion, Mica (window-vibrancy)
  demo.rs             SPOTIDWID_DEMO=1: made-up content, no sign-in, for screenshots and measuring
```

Settings and caches stay in the same folders as the Tauri app (`com.dwidar.spotidwid`), so sign-ins and the
waveform cache carry over. Native interface preferences live in `settings.json` under `ui.native`.
`SPOTIDWID_HOME=<dir>` points config and cache somewhere else (tests, demo).

## Build and run

```
cargo run -p spotidwid                 # debug
cargo build --release -p spotidwid     # target/release/spotidwid
SPOTIDWID_DEMO=1 cargo run -p spotidwid
cargo clippy --workspace --all-targets && cargo test --workspace
```
Linux needs: `libasound2-dev libdbus-1-dev libgtk-3-dev libxdo-dev pkg-config libxkbcommon-dev libwayland-dev`
(runtime: `libxkbcommon-x11-0`, `libayatana-appindicator3-1` for the tray).
`vergen` stays pinned at 9.0.6 in `Cargo.lock`.

## Looks: Glass and Clean

Both looks share one layout and one spacing scale (4/8/12/16/24 px) and type scale (11–26 px) in
`ui/theme.rs`. The sizes follow Spotify's desktop client: 38 px title bar, 220 px sidebar with 34 px items,
48 px song rows with 36 px covers, a 76 px player bar and 8 px gaps between the panels. Icons are Lucide
at one stroke width (1.7), 16 px in rows and the sidebar and 18 px in the player, snapped to whole pixels.
Only play, pause, skip and the liked heart are filled.

- **Glass** (default): translucent panels with a 5 % hairline and a 16 px radius over the album gradient.
  Strong liquid glass is kept for the player bar. Icon buttons get a quiet frosted bead (low alpha, 1 px
  rim, no refraction or shadow) that fades in on hover with a spring and takes a gentle album tint while a
  toggle is on. The sidebar selector and the selected segment use the same bead.
- **Clean**: no glass and no shader effects. Flat opaque surfaces (#121214, #1a1a1d, #222226), 1 px
  dividers and a solid player bar. The album colour appears only on the play button, the seek fill and
  the visualiser.

Change the look in Settings → Look and feel → Look.

## The album gradient

`glass.wgsl` defines one function, `backdrop(p)`: the dark base, the album gradient and the liquid
visualiser along the bottom. The gradient works like Apple Music's animated backgrounds. Four soft
colour fields circle each other with a light warp and blend by weight, so the colours flow into one
another. The three colours come from the cover (`color::pick_palette`: the strongest hues at least 40°
apart, with derived shades when the cover has only one). They change with a spring when the song changes.
The gradient moves only while music plays, and a little faster when the music is loud. **Pulse with the
bass** (Settings, on by default) makes the fields swell and glow on each kick. It reads the same spectrum
as the visualiser, so it costs no extra redraws, and it is off when motion is off. A touch of noise keeps
the soft gradient from banding.

Glass elements evaluate the same `backdrop` at refracted positions (a rounded-lens offset that bends the
rim inward) with a Vogel-disc blur, soft colour fringing, a tint and a thin specular rim. So the player bar
really refracts and frosts what is behind it without reading the framebuffer back. Limitation: iced can't
sample already-drawn widgets, so text or covers scrolling *under* a glass element are not refracted. The
layout keeps content above the player bar. The software renderer (no GPU) falls back to plain fills.

## Step 1 checkpoint (done)

Workspace + core crate; frameless window with custom controls and resize edges; backdrop and glass shader;
player bar (cover, title, liquid heart, magnetic play button, shuffle/repeat, waveform seek bar with
four styles — waveform, peaks, dots, off; right-click to switch — and volume); playback through the core;
onboarding (Client ID, sign-in, playback setup); Home (recently played), Liked Songs (virtualised), Settings
(performance Low/Balanced/Rich, motion, seek-bar style, visualiser, close to tray, notifications, sign out).
Wheel on every slider (seek: 5 s per notch), middle-click volume icon mutes, double-click/Enter plays,
arrows move the selection, mouse buttons 4/5 and Alt ←/→ go back/forward, tooltips on icon buttons,
window size/position, last page and scroll position per page remembered. Keyboard shortcuts from the
Tauri app: Space, Ctrl ←/→, Shift ←/→, Ctrl ↑/↓, Ctrl Shift M, Ctrl S, Ctrl R, Ctrl K/L, Ctrl ,.

### Measurements (17 Dec 2026, Linux container, Xvfb, **software Vulkan (lavapipe)**, release build)

| State | CPU (one core) | RSS | PSS |
|---|---|---|---|
| Onboarding, idle | 0.2 % | 209 MB | 187 MB |
| Demo, paused (idle) | 0.1 % | 212 MB | 191 MB |
| Demo, playing, Low (clock 4×/s, no visualiser, no blur) | 22 % | 215 MB | 194 MB |
| Demo, playing, Balanced (30 fps visualiser) | 357 % | 212 MB | 191 MB |

Read these with care: there is no GPU here, so lavapipe rasterises every shader on the CPU, and its
libraries are counted in the process. Of the ~190 MB PSS, about 90 MB is the software driver itself
(libLLVM 38 MB, lavapipe's memfd "VRAM" 32 MB, gallium + lvp 17 MB). The app's own share is about
30 MB heap + 18 MB binary + ~16 MB other anonymous memory. On a machine with a real GPU the driver share
differs (and the frame cost moves to the GPU), so expect roughly 60–110 MB and low single-digit CPU while
the visualiser runs; this needs measuring on real Windows/macOS hardware. Idle really is idle: nothing
redraws while paused (the hue drift runs only while music plays), and the window stops every timer while
minimised or hidden.

Not tested here: real Spotify playback (no account in the build container), the tray and the media overlay
(no D-Bus session in the container), Mica on Windows.

## Album colours

With **Settings → Use album colours** on, the accent follows the album that's playing. That covers the
active page, the playing row, primary buttons, toggles, focus rings and drop targets, and the panels take a
faint (6 %) tint. The album colour is pushed to at least 60 % saturation and 56–66 % lightness, so it stays
readable on dark panels. Near-grey covers keep the house rose. It's off by default.

## Step 2 checkpoint (done)

- **Library**, in the sidebar and as a page. It has playlists, albums, artists and podcasts, with a filter,
  sort (recent, A–Z, creator), list or grid view, and virtualised rows.
- **Search**:
  - Tabs: All, Songs, Artists, Albums, Playlists, Podcasts.
  - A top result, recent searches you can forget, and pasted `open.spotify.com` / `spotify:` links.
  - It waits 280 ms after typing, and later results never overwrite newer ones.
- **Playlist and album pages**:
  - Header cover, owner, saves, song count and length.
  - Play, shuffle, save or follow, and copy link.
  - Find in playlist, and sort (custom, title, artist, album, date added, length).
  - "Let's find something for your playlist".
- **Playlist customisation**:
  - Rename, description (300 chars), public/private, collaborative.
  - Cover upload: square-cropped and re-encoded as a JPEG under Spotify's 256 KB limit.
  - Delete, by holding the button (see step 3).
- **Drag and drop**:
  - Drag songs, playlists, albums and artists onto a sidebar playlist or Liked Songs to add them.
  - Drag a song inside your own playlist to reorder it, with an insertion line and a ghost that names the
    action.
  - Escape cancels.
- **Right-click menu on songs**: play, play next, add to queue, add to playlist…, remove from this
  playlist, like or unlike, go to album, copy link.
- **Shortcuts**: Ctrl K / Ctrl L focus search.
- **Spotify-style layout**:
  - Home and the search field sit in the middle of the title bar. Typing on any page opens the results,
    and the space either side still drags the window.
  - Lyrics, queue, devices and volume are pinned to the right edge of the player bar.

## Step 3 checkpoint (nearly done)

- **Right panel** (Ctrl Shift Q, Ctrl Shift L, or the buttons in the player bar). It remembers which panel
  was open.
  - **Queue**: now playing, next in queue, and next from the album or playlist. Double-click or Enter
    plays a song, and you drag a song anywhere in the list to reorder it. Save the whole queue as a new
    playlist.
  - **Lyrics**: synced lyrics glide to keep the line being sung in the middle, and sung lines dim. Click a
    line to jump there. Spotify's lyrics come first, then LRCLIB.
  - **Now Playing**: a big cover, the song, a small spectrum, the audio quality, and what plays next.
- **Full-screen view** (Ctrl Shift F): the cover over the album gradient, with tabs for lyrics, a spectrum
  and an oscilloscope.
- **Visualisers**: the bars rise fast and fall slowly, and peak caps hold for a moment, as in the Tauri app.
  The style can be Bars, Mirrored or Glow. They run only while they're on screen, and after a pause until
  the bars have settled. Low performance turns them off.
- **Hold to confirm**: Delete playlist and Sign out fill up while you hold them (1.1 s) and spring back
  when you let go. **Button to progress**: Save as playlist shows a spinner, then a tick or a cross.
- **Collapsible sidebar** (Ctrl B, or the button at its top): Your Library shrinks to icons and covers,
  named in tooltips. It glides on a spring and is remembered.
- **Keyboard shortcuts sheet**: press ? anywhere (or Ctrl /). It lists every shortcut and mouse action,
  with ⌘ and ⌥ on macOS.
- **Artist pages**: popular songs (five, then Show more); albums, singles and EPs, compilations and
  appears on; an artist shuffle drawn from up to ten releases; and Follow.
- **Podcast pages and Your Episodes**: episodes with their description, date, length, time left and a
  Played mark; sort newest or oldest, save an episode with +, and play from where you stopped. Episode
  lists are virtualised like song lists.
- **Your top music**: top songs and artists over the last 4 weeks, 6 months or year. Home has tiles for
  Liked Songs, Your top music and Your Episodes.
- **Devices menu** (the button by the volume): the computers, phones and speakers on your account. Pick
  one and playback moves there. While another device plays, the player bar drives it through the Web
  API, as in the Tauri app: play, pause, skip, seek, volume, shuffle, repeat, playing a list and adding to
  its queue. Its state is polled every 3 s (15 s while the window is hidden); the button turns accent and
  Now Playing says "Plays on Phone". The built-in player's own state waits aside until playback comes
  back.
- **Sleep timer** (the moon button): 5 to 90 minutes, or the end of the song. It's a chain of one-shot
  delays, at most one a minute, so nothing ticks while it waits.
- **Equalizer** (Settings, Audio & EQ): ten bands from 32 Hz to 16 kHz, a preamp, 15 presets, and a curve
  worked out from the real filters. Drag a point or scroll over it; double-click resets it. It warns when
  the peaks would clip.
- **Menus grow from the click**: song menus and the player bar's popovers spring out of the point you
  clicked, settling in about a third of a second. Motion off shows them at once.
- **Narrow windows**: at 1100 px wide or less with a panel open, the sidebar folds to covers by itself, and
  Ctrl B opens it while it's needed. Your Library's filter and sort move to a second line below 740 px.
- **Album headers** say Album, Single, EP (a single of four songs or more) or Compilation; playlists say
  Playlist, Public playlist or Collaborative playlist.
- **Demo mode** moves to the next song when one ends (repeat one plays it again), so the sleep timer's
  "end of the song" works there too.

Not tested against a real account yet: Spotify Connect and the browse pages' Web API calls (the demo
catalogue stands in). While another device plays, the queue panel still shows the queue here, and its
actions stay local apart from Add to queue.

## Next

- Winamp-style mini player with .wsz skins (in progress).

GitHub Actions build and test every push on Windows, macOS and Linux (`native-ci.yml`), and a tag
publishes the installers (`release.yml`).

## Screenshots (demo mode, software renderer)

Glass and Clean:

![Glass, Home](native/look-glass-home.png)
![Clean, Home](native/look-clean-home.png)
![Glass, Settings](native/look-glass-settings.png)
![Clean, Settings](native/look-clean-settings.png)

Step 3:

![Queue panel](native/step3-queue.png)
![Synced lyrics](native/step3-lyrics.png)
![Now Playing](native/step3-nowplaying.png)
![Full-screen lyrics](native/step3-full-lyrics.png)
![Full-screen spectrum](native/step3-full-spectrum.png)
![Full-screen oscilloscope](native/step3-full-scope.png)
![Keyboard shortcuts](native/step3-shortcuts.png)
![Sidebar collapsed to covers](native/step3-sidebar-collapsed.png)
![Artist page](native/step3-artist.png)
![Podcast page](native/step3-show.png)
![Your Episodes](native/step3-episodes.png)
![Your top music](native/step3-top.png)
![Devices menu](native/step3-devices.png)
![Sleep timer](native/step3-sleep.png)
![Equalizer with the Electronic preset](native/step3-eq.png)

Step 2:

![Library](native/step2-library.png)
![Search](native/step2-search.png)
![Playlist after renaming](native/step2-playlist.png)
![Dragging a song onto a sidebar playlist](native/step2-drag.png)
![Song menu](native/step2-menu.png)
![Edit details, Clean](native/step2-editor-clean.png)
![Album colours (Glass)](native/album-colors-glass.png)
![Search in the title bar (Clean, album colours)](native/titlebar-search-clean.png)

Step 1:

![Home](native/step1-home.png)
![Settings](native/step1-settings.png)
![Onboarding](native/step1-onboarding.png)
