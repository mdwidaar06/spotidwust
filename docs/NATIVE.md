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
  app/settings.rs     Settings: the tabs, and `Set`, the one message type for every setting
  app/menu.rs         the right-click menu: what was clicked, and what its entries do
  app/saving.rs       Liked Songs as a playlist, the add button and the Save in picker
  app/mini.rs         the Winamp-style mini player (Ctrl M), a mode of the main window
  app/mini/corners.rs round or square window corners on Windows 11
  app/widget.rs       the pop-out player (Ctrl Shift P), a second window (the app runs as an iced daemon)
  prefs.rs            what is kept under ui.native: the styles, the themes (PRESETS), colours, sizes
  start.rs            the log file, and a start without the graphics card after one that failed
  skin.rs             classic Winamp 2 skins (.wsz): sprite sheets, letters, viscolor.txt, pledit.txt
  pixelfont.rs        the 8-bit font of the Winamp player, for looks and letters a skin doesn't have
  gfx/glass.wgsl/.rs  the backdrop, and the floating glass that copies and blurs the frame under it
  gfx/cover3d*        the 3-D cover
  assets/fonts        Google Sans, Rounded and Pixelify Sans (SIL OFL), cut down; see its README
  ui/                 springs, Lucide icons, theme (the four looks), typeface, wheel-aware slider / waveform
                      seek bar, synced lyrics (lyric), menu highlight (trail), pull handle
  view/               window, title bar, sidebar, pages, player bar, virtualised track list,
                      mini player, pop-out player, Save in
  view/settings.rs    the Settings tabs and the theme pictures; view/choice.rs: segmented controls and tiles
  view/menu.rs        the right-click menu
  platform/           single instance, tray (tray-icon), media overlay (souvlaki), media keys
                      (global-hotkey), notifications (notify-rust), reduced motion, Mica (window-vibrancy),
                      taskbar play buttons (Windows)
  demo.rs             SPOTIDWID_DEMO=1: made-up content, no sign-in, for screenshots and measuring
vendor/iced_wgpu      iced's renderer with one change (see "Glass that sees what is under it")
```

Settings and caches stay in the same folders as the Tauri app (`com.dwidar.spotidwid`), so sign-ins and the
waveform cache carry over. Native interface preferences live in `settings.json` under `ui.native`.
`SPOTIDWID_HOME=<dir>` points config and cache somewhere else (tests, demo).

## Build and run

```
cargo run -p spotidwid                 # debug
cargo build --release -p spotidwid     # target/release/spotidwid
SPOTIDWID_DEMO=1 cargo run -p spotidwid
SPOTIDWID_DEMO=1 SPOTIDWID_DEMO_OPEN=mini,widget cargo run -p spotidwid   # starts in the mini player, pop-out open
cargo clippy --workspace --all-targets && cargo test --workspace
```
`SPOTIDWID_DEMO_OPEN` (demo mode only) lists what to open once the main window is up: `mini` the mini
player, `widget` the pop-out player. The window smoke test uses it.
Linux needs: `libasound2-dev libdbus-1-dev libgtk-3-dev libxdo-dev pkg-config libxkbcommon-dev libwayland-dev`
(runtime: `libxkbcommon-x11-0`, `libayatana-appindicator3-1` for the tray).
`vergen` stays pinned at 9.0.6 in `Cargo.lock`.

## Looks

There are four looks (`prefs::Look`), chosen in Settings → Look → Surfaces. They share one layout and one
spacing scale (4/8/12/16/24 px) and type scale (11–26 px) in `ui/theme.rs`. The sizes follow Spotify's
desktop client: 38 px title bar, 220 px sidebar with 34 px items, 48 px song rows with 36 px covers, a 76 px
player bar and 8 px gaps between the panels. Icons are Lucide at one stroke width (1.7), 16 px in rows and the
sidebar and 18 px in the player, snapped to whole pixels. Only play, pause, skip and the liked heart are filled.

What differs between the looks is decided in `ui/theme.rs` and `gfx/glass.rs`, not in the views. The theme
reads the look from a thread-local that `sync_scene` sets once a frame (`theme::set_look`), and `by_look`
picks a number per look. The corner radii, in the order Glass, Acrylic, Material, Clean:

| What | Glass | Acrylic | Material | Clean |
|---|---|---|---|---|
| Panels, dialogs, cards | 16 | 8 | 24 | 16 |
| Menus, wells, fields | 10 | 6 | 16 | 10 |
| Rows in lists and menus | 6 | 4 | 12 | 6 |
| Player bar | 26 | 8 | 28 | 18 |
| Covers in rows and the player bar | 10 | 4 | 12 | 8 |
| An option in a segmented control | 8 | 4 | 14 | 7 |
| Buttons with a label | pill | 4 | pill | pill |

- **Liquid Glass** (default, label "Liquid Glass"): translucent panels with a 5 % hairline over the moving
  backdrop. The player bar, menus, popovers and dialogs are glass that shows and bends what is under them
  (next section). Icon buttons get a quiet frosted bead (low alpha, 1 px rim, no refraction or shadow) that
  fades in on hover with a spring and takes a gentle album tint while a toggle is on. The sidebar selector and
  the selected segment use the same bead.
- **Acrylic** (`Look::Acrylic`): Windows'
  frosted material. The same floating pieces, but with an even blur, a tint, a fine grain and a hairline
  instead of a lens. Small corners, thin lines. The base is a little lighter than Glass.
- **Material** (after Google's current design): tonal surfaces. `theme::Tones` makes a palette from the cover's
  colour (primary, container, surface and three steps between, in tones of the eye's own lightness, L*), and
  the accent is its primary, so "Album colours on buttons" has no use and is hidden. Big round corners, no
  outlines, a play button that turns from a circle into a rounded square as the music starts, and a button
  that is on turns squarer. Nothing is blurred: the player bar and menus are solid cards (`theme::raised`).
- **Clean**: flat opaque-ish surfaces (#121214, #1a1a1d, #222226), 1 px dividers, nothing blurred, a solid
  player bar. Since 0.7.0 it has the moving backdrop, Pulse with the bass and the visualiser as well. The
  panels are more solid than in Glass (half opaque, plus half of the panel opacity setting), and the album
  colour appears on the play button, the seek fill, the visualiser and the backdrop.

`Look::floats()` is true for Glass and Acrylic: floating pieces show what is under them, so lists run on
below the player bar. In Material and Clean the layout stops above the bar, and the visualiser is drawn on the
backdrop along the bottom (`GlassPrimitive::uniforms` in `gfx/glass.rs`) rather than inside the bar. In every look "In
front" is a canvas (`view/viz.rs::front`) over the bar that clicks pass through.

## The backdrop

`glass.wgsl` paints the window's backdrop with `ground(p)`, the dark base and the chosen background style
(`prefs::Background`), and `visualiser(...)` over it along the bottom. The shader knows styles by their
number, which is their place in the enum, so the order in `prefs.rs` and in the shader must stay the same.

- **Flow** (default) works like Apple Music's animated backgrounds. Four soft colour fields circle each other
  with a light warp and blend by weight, so the colours flow into one another. Their centres are worked out
  once per frame on the CPU (`centres`). The three colours come from the cover (`color::pick_palette`: the
  strongest hues at least 40° apart, with derived shades when the cover has only one). They change with a
  spring when the song changes.
- **Aurora** is curtains of light that hang from the top and wave sideways. **Spotlight** is one wide glow
  that rises from under the player and beats. **Solid** is the base with the album's colour laid evenly over it.
- The backdrop moves only while music plays, and a little faster when the music is loud. **Pulse with the
  bass** (Settings, on by default) makes it swell and glow on each kick. It reads the same spectrum as the
  visualiser, so it costs no extra redraws, and it is off when motion is off. A touch of noise keeps the soft
  gradient from banding.
- The visualiser in the bar (`VisualiserStyle`: Liquid, Round bars, Flat bars, Blocks, Line, Ribbon) is drawn
  by the same shader, from the 64 bands, with the bass in the middle or on the left.

## Glass that sees what is under it

Before 0.7.0, glass could only evaluate the backdrop at bent positions, so text and covers under a glass
element were not bent: iced can't hand a widget the pixels already drawn. Now it can, by copying them. The
way it works, in `gfx/glass.rs` (the header comments of it and of `glass.wgsl` say the same):

1. **Where.** A floating surface (`Mode::Glass`: the player bar, menus, popovers, dialogs) is a custom wgpu
   primitive. In `prepare` it decides which part of the frame it needs: its own bounds and its shadow, plus
   twice the blur's reach (`seen`), in whole pixels. It keeps textures for that part and their blurred steps
   between frames, in sizes that are multiples of 128 so a growing menu doesn't make new ones each frame.
2. **Ending the pass.** The primitive's `draw` returns false when it needs the frame as it is so far. iced then
   ends its render pass, and calls `render` with the command encoder and the frame's texture. This is how
   the surface comes after everything under it: lists, covers, text. (The widget's content is drawn in a new
   layer above, so the surface's own text stays sharp.)
3. **The copy.** `render` copies that part of the frame into a texture (`copy_texture_to_texture`). The frame
   has to allow copying: see the next section.
4. **The blur.** A dual Kawase blur: `fs_down` passes make the copy half the size, up to seven times (enough
   for the widest blur on a screen at 200 %), and
   `fs_up` passes build it back to half size. The number of passes and how far each reaches
   (`blur_passes`) come from the blur's spread: the surface's own (12 px for menus in Glass, 24 in Acrylic)
   times the Blur setting (`Scene::blur_scale`, 0 to 2) and the screen scale. The blurred steps are 16-bit
   float so soft dark gradients don't band.
5. **The surface.** `fs_slab` draws it over the frame with the copy and the blur as inputs.
   - **Glass, the lens.** The rim of a surface is a curved bezel (its width about 1.3 times the radius,
     between 14 and 34 px). A pixel there reads the copy from a bent place: the way out of the shape times a
     curve that is flat in the middle and ever steeper at the edge, times the surface's refraction (30 px for
     menus). Red, green and blue are read at slightly different distances, so the rim fringes as real glass
     does. The middle is the blur, and the clearer, bent copy mixes in towards the rim.
   - **Brightness is held back.** Light colours under the glass are darkened by up to half (`luminance`
     above 0.2), then the tint is mixed in (0.52 for menus in Glass, 0.74 in Acrylic) and the rim catches
     light. This is so text on the surface stays readable over bright covers. How well it does is something
     to look at on real hardware: see section 12 of [TESTING.md](TESTING.md).
   - **Acrylic.** No lens: the blur, with livelier colours, a tint, a fine grain and a hairline.
   - The surface replaces the pixels it covers, so it mixes its own edge and shadow with the copy.

**When it falls back to a plain surface.** A surface is then a tinted piece of the backdrop (`fs_main`), or in
the looks that don't float a solid card (`theme::raised`):
- Performance is Low (`Scene::blur` is off), or the look is Material or Clean.
- The window's frame can't be copied (the surface doesn't allow `COPY_SRC`). The first time, it logs
  "this window's frame can't be copied: glass shows the backdrop only" and stops trying for the session.
- The graphics card can't draw into the blur's 16-bit format (an old OpenGL driver). The pipelines are built
  inside an error scope, so that is one line in the log rather than the end of the app.
- The part wanted doesn't fit in the frame (a window in the middle of a resize): that frame is plain.
- The software renderer (no GPU) is in use: it can't draw primitives at all, so every glass piece is a flat
  quad, and the backdrop is the base colour. Shadows are left out too (`theme::shadow`): that renderer doesn't
  clip them, so with every small redraw they would add up to black.
- The surface is marked `painted`: the pop-out player's card and drawer, which float over the desktop and
  have nothing of ours under them.

Beads (the quiet discs behind icon buttons and chosen options) and the pictures of whole windows in Settings
(`Mode::Picture`) don't copy anything; they are drawn from the backdrop function.

Costs: each surface that sees does one copy, up to seven down and up passes on ever smaller textures, and one
draw, every frame it is on screen. That is a few at once (the player bar, and a menu or two). Nothing changes
while nothing redraws, so idle and paused are as before. Not measured on a real graphics card yet; see
"Measurements" under 0.7.0 for what can be said without one.

### Why `vendor/iced_wgpu` exists

iced configures the window's texture for drawing into only (`RENDER_ATTACHMENT`). A texture can only be
copied from if it was made with `COPY_SRC`. iced has no setting for that, so Spotidwid carries `iced_wgpu`
0.14.0 as published (MIT, `LICENSE` beside it) with one change in `src/window/compositor.rs`,
`configure_surface`: the usages also include `COPY_SRC`, where the surface's capabilities list it.
`Cargo.toml` points at it with `[patch.crates-io] iced_wgpu = { path = "vendor/iced_wgpu" }`, and the
workspace excludes the folder from its members. `vendor/iced_wgpu/README.md` says the same.

To move to a newer iced: take the matching `iced_wgpu` from crates.io, make the same change (search for
`COPY_SRC`), and replace the folder. To drop it: if iced ever lets a window's texture be copied from, delete
`vendor/` and the `[patch.crates-io]` lines (and `vendor` from `exclude`), and run `cargo update -p iced_wgpu`.
Until then, without the change nothing breaks: `render` sees there is no `COPY_SRC` and falls back as above.

## Step 1 checkpoint (done)

The checkpoints below are kept as they were written. Where they name a place in Settings, that is where it was then:
0.7.0 moved everything into tabs (see "0.7.0" below).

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

With **Settings → Look → Fine-tune → Album colours on buttons** on, the accent follows the album that's playing (Material
always takes its colours from the cover, so it has no such switch). That covers the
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

## Step 4 checkpoint (done)

- **Liked Songs is a playlist** like the others:
  - It sits pinned at the top of Your playlists and of Your Library, with its song count.
  - Its page has the playlist header, play and shuffle, a filter, and sorting (Date added, Title, Artist,
    Album, Duration).
  - When the sidebar is collapsed, Liked Songs is the first cover.
- **The add button works as Spotify's does now.** Every song row and the player bar have a ⊕ next to the
  song:
  - The first click saves the song to Liked Songs and turns the button into a tick.
  - Clicking the tick opens **Save in**: Liked Songs and your playlists, each ticked if the song is in
    it, plus a search and **New playlist**.
  - Change any ticks, then press Done. Only the changes are sent, and a toast says what happened.
  - Alt Shift B saves the song that's playing.
- **Drag songs by their names.** Grab a song's title in a song list and drop it on a playlist in the
  sidebar, Liked Songs included, or on a collapsed sidebar's covers. A label under the pointer names the
  song and where it will go. Clicking the title without dragging still selects the row, and a double-click
  plays it.
- **Album names in song rows** are links to the album, like the artist names.
- **A calmer play button.** It leans at most 2 px towards the pointer, settles without overshoot, and
  grows 3 % on hover. Nothing else follows the pointer.
- **Winamp-style mini player** (Ctrl M, the tray, or Settings): the main window becomes a classic Winamp
  main window plus a playlist, drawn from a `.wsz` skin, or from a built-in look when none is set.
  - **Skins draw in full.** Nothing is cut off at 1×, 2× or 3× (Ctrl D cycles the size). At 125 %, 150 %
    and 200 % display scaling, a skin matches its 1× drawing pixel for pixel. On Windows 11 the window
    asks for square corners.
  - **The skin's own letters.** The clock uses the skin's number images; since 0.7.0 the title, the playlist
    and the menu all use its letter images, or the built-in pixel font (see 0.7.0). The font named in
    pledit.txt, or the closest one installed, is only for characters neither has.
  - **What was checked:** 14 real skins load, including odd zips (folders, upper-case names, Mac
    metadata, duplicate files) and Winamp's run-length encoded sheets.
  - **What differs from Winamp:** fonts packed inside a .wsz aren't loaded (Winamp 2 doesn't load them
    either), and nothing blinks while paused.
  - **Leaving:** Ctrl M again restores the full window as it was.
- **Pop-out player** (Ctrl Shift P, the button to the right of the volume, the tray, or Settings): a
  small, frameless, rounded window, 380 px wide.
  - **Like the player bar:** it has the album gradient and the look (Glass or Clean), the waveform seek
    bar, the controls, the same ⊕ / tick, and a volume button (the wheel changes the volume, a middle
    click mutes).
  - **The drawer:** a handle pulls down a drawer with **Queue** (drag to reorder) or **Lyrics** (synced;
    click a line to seek).
    - The window grows first and then the drawer springs out. Closing reverses that.
    - Near the bottom of the screen the window lifts to make room.
  - **Pin:** keeps it on top, and is on by default.
  - **Keys** in the pop-out player drive playback only: Space, Ctrl ←/→, Shift ←/→, Ctrl ↑/↓, Ctrl S,
    Ctrl R, Ctrl Shift M, and Esc to close the drawer.
  - **Remembered:** its position, pin, drawer and tab.
  - **Alongside the mini player:** both can be open at once, and the shortcuts don't clash.
  - **Drag between the windows:**
    - Drag a song, album or playlist from the main window onto the pop-out player to add it to the
      queue. Onto a row of the open queue drawer, it goes in right there.
    - Drag a row of the drawer's queue onto Liked Songs or a playlist in the main window's sidebar.
    - The label under the pointer moves to the window the pointer is over. While the button is held,
      only the window the drag started in sees the pointer, so the rows of the other window are found
      from where both windows are on the screen.
    - Not on Wayland, which doesn't tell apps where their windows are.
  - **Measured** in demo mode with software rendering:
    - Open, it adds about 18 MB, nearly all of it the second window's swapchain. Opening and closing it
      doesn't add more.
    - Paused, it draws nothing.
    - With the main window in the tray, it draws about 4 frames a second while a song plays.
- **Closing to the tray now stops drawing.** A window hidden in the tray used to be counted as visible
  again once it lost focus, so the visualiser and the gradient kept running behind it. Now it stays
  hidden and draws an empty frame until it's shown again.
- **Closing to the tray on Wayland.** Wayland has no way for an app to hide its window, so the window
  used to stay on screen. Now closing to the tray closes the main window, and the app keeps running in
  the tray.
  - Show (from the tray, or Open Spotidwid in the pop-out player) opens a new window. It comes back on
    the same page, scrolled to the same rows, with the sidebar and queue where they were.
  - If the window was closed from the mini player, the tray's Show brings back the mini player.
  - Debug builds take this path on X11 too when `SPOTIDWID_TEST_NO_HIDE=1` is set, which is how it was
    tested.

What Wayland itself doesn't allow:
- An app can't place its windows or keep them on top. The desktop decides where the pop-out player opens
  and whether it stays above other windows. Most desktops offer Always on top in the window menu
  (often Alt+Space).
- An app isn't told where its windows are, so drags stay inside the window they started in.

Checked on GitHub's Windows and Mac machines (`native-smoke.yml`, on every push that changes the app):
- **Windows Server 2025** (build 26100, the same base as Windows 11 24H2):
  - The pop-out player stays on top (`WS_EX_TOPMOST`).
  - It has no taskbar button of its own. This is read from the taskbar through UI Automation, with a
    control window that does show up, so the check can't pass by accident.
  - The mini player stays on top too.
- **macOS 26:** the pop-out player and the mini player float above other windows (window layer 3).
- Both runs keep screenshots: the skinned mini player and the pop-out player draw in full, with the
  pop-out's rounded, see-through corners.

Not tested yet:
- The mini player's square corners on a Windows 11 PC that rounds corners. GitHub's runner has no GPU
  and rounds no window's corners, so the check there can't tell.
- Alt Tab on Windows. The pop-out player probably still shows there.
- On a real Wayland desktop: closing to the tray and showing again.
- The tray's Show bringing back the mini player. The test screen has no tray to click.

## Step 5 checkpoint (done)

**The player bar**
- **The waveform is the song's own.** When a song starts, the app decodes the copy librespot keeps in its
  cache and measures its loudness every tenth of a second (`core/src/fullwave.rs`). It saves that as
  `<track>.full.v2.json`, so the song's next play shows it straight away.
  - Until then, the bar fills in as the song plays.
  - The volume knob doesn't change the wave: the measured audio is scaled back by the volume it was played at.
  - Bars map to time, so a part not measured yet stays flat. Heights are relative to the song's loudest
    moment.
  - Tested on a small Ogg file (`core/testdata/tone.ogg`) with a known loudness. Not yet with real cache files.
- **Title and artists are links** to the album (or podcast) and to each artist; they underline on hover.
- **Time left:** click the song's length to see `-1:30` instead, as in Spotify.
- **Podcasts:** back 15 s and forward 15 s in place of shuffle and repeat.
- **A ring on the play button** while the audio is on its way. It shows only when the wait passes 0.3 s,
  so quick starts don't flash it.
- **The visualiser can sit in front of the player** (Settings → Visualiser: Off, Behind, In front, Both). In
  front, it's a liquid surface along the bottom of the bar that clicks pass through. It is kept low and
  light where it crosses the time and the seek bar.

**The title bar**
- **Search starts as a small pill** and opens to full width when clicked, or with Ctrl K, Ctrl L or the
  Search page. It folds again when you click elsewhere with nothing typed, or press Escape.
- **Account button and friend activity:** see below.

**Motion**
- **Settings → Motion: System, On or Off.** System follows the computer's reduced-motion setting, and On
  animates anyway. A saved On/Off switch from 0.3 still loads.
- **Rubber band at the ends of lists** (`ui/bounce.rs`). A wheel or touchpad pull past the top or bottom
  stretches the list by up to 72 px, and it settles back without wobbling.
- **Switches** (`ui/switch.rs`): the knob travels on a spring, stretches while it moves, squashes at the end
  and widens while held. The track fills with the accent colour as the knob crosses it.
- **Segmented controls** (`ui/glide.rs`): the glass pill glides to the option chosen and stretches to its
  width.
- **Songs rise in after loading** (`ui/stagger.rs`). When a song list replaces its grey placeholder rows,
  the rows rise into place one after another, in about half a second. Switching between lists that are
  already loaded doesn't replay it.
- Everything asks for frames only while it moves, and follows the Motion setting.
- Left out: tilting a dragged song by its speed. iced can only move and scale drawings, not rotate them,
  so text can't tilt.

**Polish**
- Clean menus and dialogs sit on a lighter surface with a crisp edge and a deeper shadow. Hover and
  selection are white washes, so they show on menus as well as panels.
- The sidebar's hover in Glass was a bright half-white pill (its alpha was set instead of scaled). It is a
  quiet tint now.
- Library and search lists line their thumbnails up with the page title.

## Step 6 checkpoint: 0.5.0 (done)

**Colours** (Settings → Colours)
- `ColorSource` (album or custom) and `GradientColors` (auto, 1, 2, 3) pick the palette.
  `core::color::pick_colors` finds up to three distinct colours in a cover; `blend` turns them into the
  gradient's three.
- Colour strength, blur, panel opacity and flow speed are sliders. Blur scales the glass shader's radius
  and its taps (`Scene.blur_scale`).

**Visualisers**
- Player bar (`visualiser_style`): Liquid, Bars or Spectrum, drawn by the glass shader (`viz_bars`,
  `viz_spectrum`).
- Now Playing and full screen (`viz_style`): Bars, Mirrored, Glow, Dots, Wave and Radial, on a canvas in
  `view/viz.rs`. All take `theme::accent()`. The parts of Dots and Radial that don't move are cached.

**The 3-D cover** (`gfx/cover3d.rs`, `cover3d.wgsl`, the maths in `cover3d/scene.rs`)
- Flat or Tilted (`cover_style`), and four changes (`cover_change`): Fade, Carousel, Swipe and Cube. Each
  runs backward for Previous. Previous is read from the queue's history, or from the old song coming next
  again (going back inside a playlist leaves no history).
- One wgpu pass draws up to six cards with their reflection and shadow. Pixels away from a cover are
  skipped.
- At most six 640 px covers are kept on the GPU (about 13 MB), least recently used dropped first. The next
  and previous songs' covers load ahead.
- Frames are requested only while a change runs or the tilt settles. Motion off swaps at once.

**Motion**
- `ui/sheet.rs`: the full-screen view rises out of the player bar. Its clip grows from the bar to the page
  while the content scales up from 0.9, and it sinks back the same way.
- `ui/drawer.rs`: the right panel slides in; the page narrows with it.
- `ui/rise.rs`: a panel, page, the player's next song and each notification rise 22 px into place.
  A new key resets the content, so a switched panel starts at its own scroll position.

**CPU and GPU** (Linux container, Xvfb, software Vulkan, so GPU times are much higher than on real
hardware)
- Paused or hidden: 0% CPU; nothing draws.
- Playing: the app's own work per refresh (update, view, layout, draw) is about 0.6 ms in a debug build,
  well under 1% of a core in release. The rest is iced and wgpu presenting the frame.
- The glass shader works out the gradient's centres and the blur disc once per frame instead of per
  pixel. Each blur tap does about a third of the work, and stills match to within 2/255 (dithering only).
- `lazy` was tried for caching views. It caches view and diff but not layout, and needs views that don't
  borrow the app, so it was left out for a small gain.

**Fixes**
- Glass is drawn where the renderer puts it (`glass::place`): inside a scrolled list, or the scaling
  full-screen sheet, the shader used the layout position, so segmented controls lost their highlight on a
  scrolled Settings page.
- Every choice in the settings falls back on its own when a newer version saved a value this one doesn't
  know (`known_or_default`); before, one unknown value reset everything.
- Ctrl ←/→ and the media keys go through the same message as the buttons, so they skip in demo mode too.

**Building from more than one worktree:** worktrees share `target/`, and the core crate gets the same
artifact hash in each, so cargo can pick up another checkout's build of it. Touch
`crates/core/src/*.rs crates/app/src/main.rs` before building.

## Touch (0.6.0)

`ui/touch.rs` sits under each window's content (`touch::layer` in `view::window`). It eats raw touch events
and replays them to the content as mouse events, so every widget that works with a mouse works with a
finger, without touch code of its own.

- **Gestures** is a small state machine with no iced types in it, so it's unit tested. A finger first goes
  to Pending. Moving past 10 px starts a scroll, locked to one axis, and calls off the press. Lifting before
  140 ms is a tap; staying still past it presses; past 500 ms it becomes a hold (lift for the context menu,
  move to drag). Lifting a scroll starts a fling that decays exponentially (time constant 0.42 s).
- **Zones.** Before deciding, the layer asks the content what is under the finger with a throwaway probe
  event. Widgets answer with `touch::claim`: `Direct` (sliders, the seek bar, hold buttons, the pull-down
  panels, the player bar and title bar) gets the press and every move at once; `Grab` (song rows) turns a
  hold into a drag; `Swipe` hands horizontal drags to a `touch::swipe` widget, which follows the finger on a
  rubbery curve and skips past 64 px or a fast flick.
- **Scrolling** is sent as pixel wheel events (finger dy), so iced's scrollables and `ui/bounce.rs` need no
  changes. While `touch::scrolling()` is true the rubber band follows the finger instead of springing.
- **Hover.** After a touch the content sees `Cursor::Unavailable`, so no hover stays behind. Any mouse event
  that isn't an echo switches back. Windows promotes every touch to mouse messages and winit passes them on,
  so mouse events within 500 ms of a touch are dropped.
- Ripples and the hold ring are quads in one layer on top, drawn only with motion on. Frames are requested
  only while a fling, ripple or ring runs; idle CPU is unchanged.
- `SPOTIDWID_TOUCH_MOUSE=1` makes the left mouse button act as a finger, for trying it without a
  touchscreen.

## 0.7.0

**Themes and styles** (`prefs.rs`)
- `Styles` is what a theme sets, nine choices: `look`, `typeface`, `background`, `visualiser`,
  `visualiser_style`, `seek_style`, `viz_style` (the spectrum), `cover_style` and `lyrics_motion`. A theme leaves out the colours,
  motion, performance, the finer sliders, the bass side and how the cover changes. `Prefs::styles()` reads the
  ones in use and `set_styles` writes them, so a theme is a single assignment.
- `PRESETS` has seven themes: Liquid Glass, Acrylic, Material, Clean, Aurora, Stage and Arcade. The first is
  `Styles::default()`. `Styles::preset()` says which theme the current styles are, if any. A test checks that
  each theme is recognised as itself and that applying one changes nothing else.
- **Yours.** `Prefs::mine` keeps a mix of your own that a theme replaced. `Prefs::keep_mix` runs before a theme
  or a surprise is applied and decides whether there is one to keep: not when the styles are a theme, and not when
  they are what Surprise me made last (`Prefs::surprise`, saved too, so it still holds after a restart) unless
  you changed something after. The last card of the gallery is `mine`, or the styles in use when they match no theme.
- `Styles::random(seed)` makes any mix from a SplitMix64 stream. The visualiser is never Off, so a surprise
  shows something. The same seed gives the same mix (tested).
- Every choice loads with `known_or_default`, so a value saved by a newer version resets only itself.
  The old switches for visualiser and motion still load (`visualiser_compat`, `motion_compat`).
- Names changed in 0.7.0 (the saved value did not): Glass is "Liquid Glass", visualiser Bars is "Round bars" and
  Spectrum is "Line", seek bar Off is "Line", spectrum Dots is "Blocks".
- Seek bar: Waveform, Peaks, Dots, Blocks, Wavy, Line (`SeekStyle`; Blocks and Wavy are new). Wavy
  (`ui/slider.rs`) draws a line that runs along the played part while a song plays, in 40 ms frames; it asks
  for frames only then, and holds still with motion off. Spectrum: nine `VizStyle`s, three new (Flat bars,
  Steps, Needles), drawn by `view/viz.rs` on a canvas; the parts that don't move are cached.

**Settings** (`app/settings.rs`, `view/settings.rs`, `view/choice.rs`)
- Five tabs, `Tab`: Look, Player, Lyrics, Sound, App. Look has the themes, then "Make it yours": Surfaces, Font, Background,
  Pulse with the bass, Colours from (and Your colour), and a fold, **Fine-tune**, with
  Gradient colours, Album colours on buttons (hidden with a custom colour and in Material), Colour strength,
  Blur (Glass and Acrylic only), Panel opacity and Flow speed. A Reset shows beside Fine-tune once the four sliders
  differ from the start. Player has the seek bar, the visualiser, its styles and bass side, the spectrum, the
  album cover and how it changes. Sound has the playback engine and the equalizer. App has the window, motion and
  performance, the small players (pop-out, Winamp, skin) and About (sign out, shortcuts, version).
- The Lyrics tab sets `lyrics_motion`, `lyrics_size`, `lyrics_align`, `lyrics_blur` and the core's `lyrics_source`.
  Its preview is the real widget (`lyric::Lines` with `scrolls: false`) on a few lines of its own, on a clock that
  starts over at the end (`settings::Sample`). It asks for frames only while the tab is on screen.
- Below 520 px a setting's control goes under its name (`STACK_UNDER`), and the tabs sit closer together.
- **One message type.** Everything a Settings control does is `Message::Set(Set)`, handled by
  `settings_update`, in place of a message for each setting. Sliders apply live while dragging and save on
  release (`Set::Save`). `restyle` is what a change ends in: it saves, applies the typeface, updates the scene
  and the colours.
- **Pictures.** `view/choice.rs` has the segmented control (with the pill that glides, a `Bead` glass element),
  `tiles` and `grid`. Seek bar tiles are the real `Slider` with a made-up wave. Visualiser tiles are
  `view/viz.rs::picture`; spectrum tiles are `viz::spectrum` with a made-up `SAMPLE`; tiles are drawn inside
  `still`, so they take no events. Each theme's card is `picture`: the window in small, with its real backdrop
  (`Mode::Picture`, shader mode 2, laid out as a 640 px window) under blocks for the sidebar, page, panel and
  player bar, built with `App::in_styles`, which sets the look and the accent for the picture alone.
  This costs a draw for each card, so it only runs on the Look tab.

**The right-click menu** (`app/menu.rs`, `view/menu.rs`, `ui/trail.rs`)
- `On` says what was clicked: a row of a page, a row of the queue, the song playing, or an `Entry` (playlist,
  album, artist, podcast). `Menu` keeps it with the item as it was when the menu opened, so a queue that moves
  on under it doesn't change the target (`find` looks the item up again).
- `Card` builds what is shown: the cover and name, a row of tiles (`Play`, `Play next`, `Queue` or `Remove`,
  `Like` or `Save`; for entries `Play`, `Shuffle`, `Play next`, `Queue`) and a list (Add to playlist, Remove
  from this playlist, the pages the song leads to with `leads_to`, Copy link; for entries Go to, Edit details,
  Follow or Save to Your Library, Copy link). Every part has a fixed height, so `Card::height` knows the whole
  before layout and the card is placed inside the window without measuring.
- `ui/trail.rs`: one highlight that glides from row to row on a spring and fades out when the pointer leaves.
  Rows under it don't highlight by themselves. The menu opens out of the click (`ui/grow.rs`).

**Typefaces** (`ui/typeface.rs`)
- Every text asks for "the sans-serif", so a change of face has to change what that means. The nine files
  (Regular, SemiBold and Bold of Google Sans, Google Sans Rounded and Pixelify Sans) are embedded with
  `include_bytes!`, loaded once into the text engine's font database, and `apply` points the sans-serif family
  at the chosen one. It then loads an empty font collection, which is what makes every text lay itself out
  again. System leads to whatever the database called its sans-serif before.
- The files are cut to Latin, Greek and Cyrillic, with no hinting, so other scripts come from the system's
  fonts. They are under the SIL Open Font License; `assets/fonts/README.md` says what each was cut from, and
  `THIRD_PARTY.md` has the credits. `sample` gives a face to name it in Settings, whatever the app is set in.
- The Winamp player keeps its own letters.

**Starting** (`start.rs`)
- What the app logs goes to the console and to `spotidwid.log` in the cache folder, up to 2 MB a run; the run
  before is kept as `spotidwid.old.log`. Panics are logged too. Secrets never are.
- A graphics driver can take the whole app down while the first frames are drawn, and no code of ours runs then.
  So a start leaves a file, `starting`, in the settings folder, and takes it away 20 s after the window opened or when
  you quit. If it is still there at the next start, that one uses the software renderer (`ICED_BACKEND=tiny-skia`),
  once, and a notice says so. The start after that uses the graphics card again.

**Windows**
- The main window asks for rounded corners when it opens (`window_settings`, on Windows) and again whenever the
  Winamp player gives the window back (`corners::set(window, false)` now asks for `DWMWCP_ROUND`, not the
  system's default, which may keep a window with no title bar square). The Winamp player still asks for square
  corners and no edge line. Older Windows refuses both requests and nothing changes.

**Lyrics** (`ui/lyric.rs`, `core/src/lyrics.rs`, `prefs.rs`)
- Synced lyrics are one widget that draws every line itself: the app says which line is being sung and where
  the list is, and each line moves by its own spring. Nothing is rebuilt while lines move. A line is one
  text layout drawn several times for the blur and the glow, and a line that swells is drawn larger, never laid
  out again, so it can't wrap differently.
- A line that has times for its words is lit word by word. They come from enhanced LRC (`<mm:ss.xx>` marks)
  and from Spotify's lyrics that are timed by syllable, used only when they add up to the whole line and run
  in order. A line that has only its start lights up whole and pulses into the next, with no light running
  across it.
- `LyricsMotion` is Pulse, Glide, Fade, Bounce or Stage; `LyricsSize` Small, Medium or Large; `LyricsAlign`
  Left or Centre; `lyrics_blur` blurs the lines away from the one sung. They are saved with `known_or_default`
  like the others. Frames are asked for only while something moves or a word is sung.
- Where the lines are depends on their measured heights, so a change of typeface, size, alignment or movement
  measures them again (`lyrics_restyle`).

**The Winamp player's letters** (`skin.rs`, `pixelfont.rs`, `view/mini/text.rs`)
- The title and the playlist are drawn from the skin's text.bmp, read as shapes (`Letters` in `skin.rs`) so
  they can take other colours, when the sheet has usable letters. Otherwise, and with no skin, they use the
  built-in 8-bit font in `pixelfont.rs` (capitals 7 dots tall, up to 8 dots wide, accented letters put
  together from a letter and its accent). The marquee moves in skin pixels, not in letters, and the menu is drawn
  in the same letters.
- What neither has (Japanese, Cyrillic, Arabic, emoji) stays in a system font: just those stretches of a line, in
  a layer over the picture (`text::over`).

**Shortcuts in words** (`help::keyed`)
- Tooltips and notes are written with "Ctrl"; `keyed` turns that into ⌘ and ⇧⌘ on a Mac. Every tooltip goes
  through `tip_at`.

**Measurements**

Release builds, 1280×820, the demo's song playing, two rounds. Four cores and no graphics card: `llvmpipe` draws
in software and stands in for one. Percent of one core, about the same frame rate everywhere.

| | The app itself | Drawing |
|---|---|---|
| 0.6.0 Glass | 5.7 | 332 |
| 0.6.0 Clean | 5.3–5.7 | 68–69 |
| 0.7.0 Liquid Glass | 6.3–6.8 | 156–160 |
| 0.7.0 Acrylic | 7.0–7.2 | 166–172 |
| 0.7.0 Material | 6.7–7.0 | 151 |
| 0.7.0 Clean | 5.7–6.2 | 161–168 |

- Clean draws more than it did because it has the moving background and the visualiser now. With the background
  on Solid and the visualiser off it is where it was. The moving background is about 70 of these points, round
  bars 60, flat bars 20.
- Paused: no frames at all, 0–0.2 % for the app.
- **A path in a canvas costs a pass over the whole window.** iced draws every canvas path through a
  multisampled picture as large as the window, filled and copied each frame: the wavy seek bar was more than half
  of Material's drawing until it became a row of round quads. Fine for something still (the equalizer), wrong for
  anything that moves.
- Memory with Liquid Glass: 216 MB, against 203 with 0.6.0. The software driver and the system's libraries are
  about 180 of it, and the difference is that driver's compiled effects. The app's own part is its program file
  (21 MB) and about 5 MB of heap.
- Not measured on a real graphics card. There, the drawing column is the card's work, and its driver takes the place
  of the software one.

## Taskbar play buttons (Windows)

Hovering Spotidwid's taskbar button shows **Previous, Play / Pause and Next** under the window preview, as
in Spotify and Windows Media Player (`platform/taskbar.rs`). They do what the tray's items do, and the
middle one shows Pause while music plays. The mini player is the main window, so it has them too; the
pop-out player has no taskbar button. They're added whenever Windows reports the window's taskbar button
(`TaskbarButtonCreated`), so they come back after the tray or an Explorer restart. Clicks arrive as
`WM_COMMAND` through a subclass of winit's window (`SetWindowSubclass`). The white icons are drawn in code
at the system's small-icon size. If a step fails, the window just has no buttons.
- **Tested:** the drawing, the button ids and when the Play / Pause button changes, on every system.
- **On GitHub's Windows machine (18 Dec 2026):** Windows accepted the three buttons (the app logged
  `thumbnail toolbar added (Previous, Play/Pause, Next)`). The hover preview itself didn't show up for UI
  Automation there, which is common on a runner with no GPU, so the buttons in the preview still need a
  look on a real PC. `native-smoke.yml` keeps checking both, for information.

## Playback engine (Settings → Sound)

Settings → Sound → Playback engine chooses between the built-in player and Spotify Soloist (`app/engine.rs`,
`view/engine.rs`). With the built-in player it's a single row. With Soloist it also has: where `soloist.exe`
is (Browse… or Reset), a link to download it, the API key (saved straight to the system keyring with
`secrets::set`, or read from `.env`; the field never shows or logs it), the device name (cleaned and saved
on Enter or when the field loses focus), and Start or Stop with a live status line.

- Choosing Soloist saves the setting and, once Soloist and a key are there, starts it. Spotidwid then looks
  for it among the Spotify Connect devices (every 1.5 s, up to 20 times) and hands what plays here over to
  it, as the devices menu does. With Soloist as the engine, it starts at launch instead of the built-in
  player; then it only becomes the device the controls drive (nothing starts playing by itself, unlike the
  Tauri app), and the welcome screen doesn't ask for the playback sign-in.
- Choosing Built-in stops Soloist, brings the player bar back here, and starts the built-in player if it
  isn't running yet.
- Soloist's status is read every 4 s only while Settings shows it. Demo mode keeps the key in memory (it
  never writes to the keyring) and pretends to start Soloist.

## Account button and friend activity

- **Account button** (top right of the title bar, as in Spotify): your profile picture from `/me`, loaded
  through the cover cache, or the first letter of your name on a quiet colour. It replaces the plain
  person icon and name at the bottom of the sidebar, which had no room in the collapsed sidebar.
  - Click it for a menu that grows out of the button like the player bar's popovers: your name and plan
    (`/me` has no e-mail address without the `user-read-email` scope, which the app doesn't ask for),
    **Account** and **Profile** (open in the browser), **Friend activity**, **Settings**, and **Sign out**
    (hold to confirm, as on the Settings page).
  - Demo mode shows "Demo" with the stand-in picture.
- **Friend activity** (the people button left of your picture, or the account menu): what the people you
  follow are listening to, in the right panel next to the queue and lyrics. The open panel is remembered.
  - Each friend has their picture (with a green dot while listening), their name, how long ago
    ("now" within five minutes, then "12 min", "3 h", "2 d"), the song and artist, and the playlist or
    album it was played from. Click the song to play it, the artist, album or playlist to open its page.
  - It's fetched when the panel opens and then every 60 s, only while the panel is open and the window is
    on screen. The timer is a subscription that exists only then, so nothing runs otherwise.
  - It shows a set-up message until playback is set up, a note when the list is empty (Spotify's own
    Friend Activity setting has to be on for the people you follow), and an error with a Try again
    button.
  - **Unofficial and untested.** Spotify's public Web API has no friend activity endpoint. The panel
    asks the same internal service Spotify's own app uses, `GET /presence-view/v1/buddylist` on spclient,
    through librespot with the playback session's token (`crates/core/src/friends.rs`). It could only be
    tried with the parser's tests and in demo mode here, never against a real account, and it can stop
    working whenever Spotify changes it. The panel says so in a line at its bottom.


## Next

- Look at the glass on real graphics cards: that text over the player bar and menus stays readable with bright
  covers under it, what it costs in GPU time (every surface that sees copies and blurs part of the frame each
  frame), and that the frame can be copied on each system. So far it has been seen drawn in software on Linux
  (every picture below), and GitHub's Windows and Mac machines start it.
- Try Liked Songs, Save in and the browse pages against a real account. The demo catalogue stands in
  so far.
  - Until then, `web.rs` has tests that run the Save in calls against a stand-in server (`against_a_server`):
    saving and unsaving songs, asking which are saved, adding at a place (in chunks of 100),
    removing, creating a playlist, reading a playlist and counting Liked Songs.
  - Each call is tested on Spotify's February 2026 routes, and on the fall back to the old ones (used
    once, then remembered) that older apps still need.
- Code signing for the installers needs a certificate in the owner's name (options and costs in
  [RELEASING.md](RELEASING.md#code-signing)). The pipeline itself is proven: a run with a throwaway
  certificate (18 Dec 2026) signed the installer, the portable exe, the installed app and the
  uninstaller, and Windows reported all four as Valid with a DigiCert timestamp.
- A Settings row for the optional Client Secret. For now it's set in `.env`
  ([SETUP-WINDOWS.md](../SETUP-WINDOWS.md#optional-secrets)). The playback engine and the Soloist API key
  have theirs: Settings → Sound → Playback engine.
- Say in the app when a new version is out. For now that takes a look at the Releases page.
- Light versions of the looks. All four are dark.
- Try touch on a real touchscreen, above all on Windows: so far it was tried with `SPOTIDWID_TOUCH_MOUSE=1`
  on Linux. Still to see: that promoted mouse clicks are dropped, and that a finger on the title bar drags
  the window.
- Try Spotify Soloist with a real `soloist.exe` and API key on Windows: starting it, the hand-over once it
  shows up as a device, and switching back to the built-in player. Demo mode only pretends to start it.

GitHub Actions build and test every push on Windows, macOS and Linux (`native-ci.yml`), and a tag
publishes the installers (`release.yml`). Every Windows installer build installs the setup silently,
checks the files, the Start menu shortcut and the exe's details (and the signatures, once signing is
set up), then uninstalls it again. `native-smoke.yml` starts the demo on real Windows and macOS
desktops, in the mini player with the pop-out player open, and checks from the system's side that the
pop-out player is on top (Windows: WS_EX_TOPMOST; macOS: a window layer above 0) and, on Windows, that the
taskbar shows no button for it. It also looks at the mini player's corners on Windows 11 (for information
only: a runner without a GPU doesn't round corners), and that the taskbar play buttons were added (also for
information). Screenshots are in the run's `smoke-<os>` artifact.

## Screenshots

Version 0.7.0 in demo mode, drawn without a graphics card. The songs, covers and friends are made up.

The four looks, with the right-click menu open. Smaller together in [looks.jpg](native/looks.jpg):

![Liquid Glass](native/look-glass.jpg)
![Acrylic](native/look-acrylic.jpg)
![Material](native/look-material.jpg)
![Clean](native/look-clean.jpg)

Settings:

![Look: themes and styles](native/settings-look.jpg)
![Player: seek bars and visualisers](native/settings-player.jpg)
![Lyrics, with their preview](native/settings-lyrics.jpg)
![Sound: Spotify Soloist, not installed yet](native/settings-sound.jpg)
![Sound: the equalizer with the Electronic preset](native/settings-equalizer.jpg)

Pages:

![Welcome, before signing in](native/welcome.jpg)
![Your Library](native/library.jpg)
![Search](native/search.jpg)
![Liked Songs, with the sidebar collapsed to covers](native/liked-collapsed.jpg)
![An artist](native/artist.jpg)
![A podcast](native/podcast.jpg)
![Your Episodes](native/episodes.jpg)
![Your top music](native/top-music.jpg)

Panels and popovers:

![Now Playing](native/now-playing.jpg)
![Lyrics](native/lyrics.jpg)
![Friend activity](native/friends.jpg)
![Devices](native/devices.jpg)
![Sleep timer](native/sleep-timer.jpg)
![Save in](native/save-in.jpg)
![Account](native/account.jpg)
![Keyboard shortcuts](native/shortcuts.jpg)

Full screen:

![Lyrics that pulse](native/full-lyrics.jpg)
![Lyrics on stage, one line at a time](native/full-stage.jpg)
![Spectrum](native/full-spectrum.jpg)
![Oscilloscope](native/full-scope.jpg)

The small players:

![Pop-out player with the queue](native/popout-queue.jpg)
![Pop-out player with lyrics](native/popout-lyrics.jpg)
![Winamp player, built-in look at 2×](native/winamp.png)
