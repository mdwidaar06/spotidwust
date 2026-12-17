# Handoff notes

State of Spotidwid when it moved to Claude Code (17 Dec 2026).

## Done and checked
- Rust core (`src-tauri/src`): two PKCE sign-ins (user's Client ID for the Web API on `http://127.0.0.1:8989/login`; librespot playback client on port 8898), refresh tokens in the OS keyring, settings in `settings.json`, librespot 0.8 player at up to 320 kbps with preloading/gapless, editable queue (`queue.rs`, 3 unit tests), audio tap feeding waveform peaks (cached per song), 64-band spectrum and oscilloscope, media keys, `.wsz` file reading. `cargo check` clean, `cargo test --lib` passes.
- Svelte UI (`src`): Liquid Glass and Classic layouts (light/dark, accent colour, Mica/Acrylic/solid), title bar, sidebar library with drag-to-playlist, Home, Search, Library, Liked Songs, Playlist (edit, reorder, follow), Album, Artist, Settings (Client ID, sign-ins, quality, look, skin picker, shortcuts), Onboarding, full-screen Now Playing, queue panel with drag between lists, lyrics (Spotify then LRCLIB), devices menu (Spotify Connect), context menu, keyboard shortcuts, Winamp mini player with `.wsz` skins (6 vitest tests), waveform/spectrum/oscilloscope.
- `npm run check` (svelte-check): 0 errors. `npm run build`: builds. `npx tauri build --debug --no-bundle` builds on Linux and the UI renders (onboarding, glass and classic layouts were screenshot-checked with demo data).
- README with setup and honest limits, MIT licence, credits, GitHub Actions Windows installer workflow (`.github/workflows/build.yml`).

## Not yet tested
- Nothing has been run against a real Spotify account yet: sign-in, playback, queue sync, Web API calls and lyrics all need a real test on Windows with Premium.
- The Windows build has not run yet; the first push starts the Actions workflow, so check it for Windows-only compile errors.
- Mini player window resizing and Mica/Acrylic switching only matter on Windows.

## Left to do
- Soloist playback engine (settings has an `engine` field; nothing behind it).
- Podcast pages and episode playback (Library lists saved shows only).
- Windows Media Player `.wmz` skins, MilkDrop visualisations.
- Spotify-made playlists (Discover Weekly etc.) and recommendations are closed to new developer apps; nothing to do unless Spotify reopens them.
- Polish: queue reorder only works for local playback (Web API limit); remote devices only get add-to-queue.

## Build
```
npm install
npm run tauri dev      # live reload
npm run tauri build    # installer in src-tauri/target/release/bundle
```
Checks: `npm run check`, `npx vitest run`, `cargo test --manifest-path src-tauri/Cargo.toml --lib`.
Linux needs: libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libsoup-3.0-dev libasound2-dev pkg-config.
Note: `vergen` is pinned to 9.0.6 in Cargo.lock (newer versions break librespot-core 0.8's build script). TypeScript stays on 5.x because svelte-check refuses 7.
