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

## The glass

`glass.wgsl` defines one function, `backdrop(p)`: the dark base, the faint album hue (three soft blobs that
drift slowly) and the liquid visualiser along the bottom. The window background draws it; glass elements
evaluate the same function at refracted positions (a rounded-lens offset that bends the rim inward, as
`liquid.ts` did) with a Vogel-disc blur, chromatic fringing at the rim, a tint and a specular edge. So the
player bar really refracts and frosts what is behind it — the hue and the visualiser — without reading
the framebuffer back. Limitation: iced can't sample already-drawn widgets, so text or covers scrolling
*under* a glass element are not refracted; the layout keeps content above the player bar.
Glass is used on floating things only: the player bar, the sidebar selector, the selected segment of
segmented controls, and beads on icon buttons (shown on hover, kept and album-tinted while a toggle is on).
The software renderer (no GPU) falls back to plain translucent fills.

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

## Next

2. Library (playlists, albums, artists, podcasts; filter and sort) in the sidebar and as a page; Search
   (tabs, top result, recent searches, pasted links). Playlist page with editing: rename, description,
   cover upload (rfd), public/private/collaborative, drag to reorder, sort, add/remove, delete; drag songs,
   albums and queue items onto sidebar playlists to add them.
3. Everything else in the brief: artist, album, show, Your Episodes, top music; queue panel with
   drag-anywhere reorder and tilt; lyrics, Now Playing and full screen; devices menu, sleep timer, context
   menus that grow from the click; EQ UI with curve and presets; Winamp mini player; spectrum and
   oscilloscope; hold-to-confirm and button-to-progress.
4. GitHub Actions for Windows, macOS and Linux.

## Screenshots (demo mode, software renderer)

![Home](native/step1-home.png)
![Settings](native/step1-settings.png)
![Onboarding](native/step1-onboarding.png)
