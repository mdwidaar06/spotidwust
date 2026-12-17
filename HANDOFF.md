# Handoff notes

> Native port in progress on branch `native-iced` (repo Spotidwust): see `docs/NATIVE.md` for its status, layout and measurements.

State of Spotidwid on 17 Dec 2026 (v0.2.0).

## Done and checked
- Rust core (`src-tauri/src`): two PKCE sign-ins (your Client ID for the Web API on `http://127.0.0.1:8989/login`; librespot playback client on port 8898), refresh tokens in the OS keyring, settings in `settings.json`, librespot 0.8 player at up to 320 kbps with preloading/gapless, editable queue (`queue.rs`), audio tap feeding waveform peaks (cached per song), 64-band spectrum and oscilloscope, `.wsz` file reading.
- v0.2.0 added:
  - `secrets.rs`: optional Client Secret (sent as Basic auth on token requests for the Web grant only) and the Soloist API key. Read from Windows Credential Manager, else `SPOTIDWID_CLIENT_SECRET` / `SOLOIST_API_KEY` from the environment. `.env` is loaded from next to the exe, then `%APPDATA%\com.dwidar.spotidwid\`, then the current folder. The interface can set or clear a secret and learn where it came from, never read it. Never written to settings.json; redacted from the Soloist log.
  - `soloist.rs`: Spotify Soloist engine. Finds `soloist.exe` (Settings path, next to Spotidwid, PATH), starts it with `--device-name` and `--api-key`, no console window, captures its output, stops it on exit. The UI then finds the Connect device by name and plays to it through the Web API (`player.useSoloist()`).
  - `media.rs`: Windows media overlay (SMTC) / MPRIS via souvlaki on the main thread; falls back to global media-key shortcuts if unavailable. Tray icon with play/pause/next/previous/mini player/quit; optional close-to-tray. Single instance. Notifications on song change (optional).
  - Web API layer (`src/lib/spotify.ts`) handles Spotify's February 2026 changes: tries `/me/library` (uris in the query, 40 per call), `/playlists/{id}/items`, `POST /me/playlists` first and falls back to the old endpoints, remembering which works. Playlist entries accept `item` or `track`. Artist top tracks fall back to a search for the artist's songs. Removed sections (new releases, related artists) are hidden when Spotify refuses.
  - UI: artist page (popular, latest release, discography incl. appears on, shuffle everything, follow, copy link); search (all types incl. podcasts and episodes, top result, show more paging, recent searches, pasted Spotify links); podcast show pages, Your Episodes, episode playback (resumes where you left off) and saving; Your top music; library sort/filter; playlist cover upload, public/collaborative, delete, sort, "find songs to add"; sleep timer; settings for engine, secrets, lyrics source, start page, tray, notifications, cache size and clearing, version.
  - `SETUP-WINDOWS.md` and `scripts/setup-windows.ps1`.
  - Design round: `eq.rs` 10-band RBJ biquad equalizer (low/high shelf + 8 peaking, ±12 dB, preamp, soft clip) running in `TapSink` before the analyser; settings in `settings.json` → `equalizer`, changed live with `set_equalizer`. UI: `Equalizer.svelte` (presets and response curve from `src/lib/eq.ts`, same maths as Rust).
  - Appearance editor (`AppearanceSettings.svelte`): theme presets, accent swatches or album-art accent (`lib/color.ts` picks a cover colour), colour-matched headers, blur/opacity/glow/radius/scale sliders applied live, density, fonts, visualiser style, sidebar collapse, Winamp skin, custom CSS. All stored in `settings.json` → `ui` (`UiPrefs` in `lib/theme.ts`) and applied as CSS variables by `applyTheme`.
  - Settings page has a section nav (sticky side list, or a pill bar when the window is narrow). Keyboard shortcut overlay on `?` / Ctrl /.
- Checks run here (Linux): `npm run check` 0 errors/warnings, `npx vitest run` 13 tests, `cargo test --lib` 11 tests, `npm run build`, and `cargo check --lib --target x86_64-pc-windows-gnu` (compiles the Windows-only SMTC/HWND and CREATE_NO_WINDOW code). The new pages were screenshot-checked in a browser with mocked Tauri and Spotify responses, both layouts.

- Latest round (Tauri app, on `main`):
  - Motion toolkit `src/lib/motion.ts` (glide, magnetic, tilt, popFrom, stagger, portal), `LikeButton`, `HoldButton`, `ProgressButton`; side panels glide in; search can fold into a button (Settings → Appearance).
  - Liquid refraction `src/lib/liquid.ts`: per-element SVG displacement filter in `backdrop-filter` (Chromium only) on the player bar, search and menus. The player bar floats over the content in the glass layout.
  - Album colour is `--album` (player bar, visualisers, the faint drifting hue); `src/viz/BarGlow.svelte` is the full-width bar visualiser.
  - Queue reordering uses pointer events (`QueuePanel.svelte`); `dragDropEnabled: false` in tauri.conf.json so HTML drag works on Windows.
  - Mini player snaps the window to the skin size at 1×/2×/3× (Ctrl+D, right-click menu).
  - Performance: large panels no longer run a live backdrop blur (only `.frost` floating pieces do); the clock ticks 4×/s while playing, 1×/s paused; visualisers draw only on new data; the hue drifts in steps; list thumbnails use 64 px covers; off-screen track rows use content-visibility; the backend stops sending visualiser frames while the window is hidden or minimised; WebView2 is set to its low memory target while hidden. Measured in headless Chromium: main-thread CPU paused 2.5% → 0.9%, playing 4.9% → 3.6%. WebView2 itself needs roughly 100–150 MB, so a much smaller footprint needs the native port.
- Next: the native port, see `docs/PORT-NATIVE-ICED.md`.

## Not yet tested
- Nothing has been run against a real Spotify account. Sign-in, playback, the 2026 endpoint fallbacks, Soloist and lyrics all need a real test on Windows with Premium.
- Soloist: only the launch flags (`--device-name`, `--api-key`) are taken from Spotify's docs; developer.spotify.com wasn't reachable from the build machine, so its WebSocket API isn't used. If Soloist needs extra flags (pairing mode, bind address), add them in `soloist.rs`.
- The full Windows MSVC build/installer runs in GitHub Actions (`.github/workflows/build.yml`).
- Tray, SMTC overlay, notifications and Mica/Acrylic only matter on Windows.

## Left to do
- Windows Media Player `.wmz` skins, MilkDrop visualisations.
- Spotidwid as a Spotify Connect receiver for the built-in player (librespot-connect) so it shows on phones; would need the queue to sync with Connect state.
- Spotify-made playlists (Discover Weekly etc.), recommendations, related artists and browse categories are closed to new developer apps.
- Queue reorder only works for local playback (Web API limit); remote devices and Soloist only get add-to-queue.

## Build
```
npm install
npm run tauri dev      # live reload
npm run tauri build    # installer in src-tauri/target/release/bundle
```
Checks: `npm run check`, `npx vitest run`, `cargo test --manifest-path src-tauri/Cargo.toml --lib`.
Linux needs: libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libsoup-3.0-dev libasound2-dev libdbus-1-dev pkg-config.
Note: `vergen` is pinned to 9.0.6 in Cargo.lock (newer versions break librespot-core 0.8's build script). TypeScript stays on 5.x because svelte-check refuses 7.
