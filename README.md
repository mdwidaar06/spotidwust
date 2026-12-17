<p align="center"><img src="public/logo.svg" width="96" alt="Spotidwid logo"></p>

# Spotidwid

A fast, good-looking Spotify desktop player for Windows, in the spirit of [Spotifast](https://github.com/crmne/spotifast): a queue you can drag around, the best audio quality Spotify gives third-party players, a Liquid Glass look or a classic Spotify-style layout, Winamp skins and a live waveform.

Built with a Rust core (Tauri 2 + librespot) and a Svelte interface, so it starts quickly and uses little memory.

## What it does

- **Plays music on this computer** at up to 320 kbps through librespot, with gapless playback and optional volume normalisation. Your computer also shows up as a Spotify Connect device called *Spotidwid*.
- **Controls your other devices** (phone, speakers, the Spotify app) and moves playback between them.
- **A real, editable queue.** Drag songs to reorder them, drag between *Next in queue* and *Next from* the current playlist, remove songs, clear the queue, jump to any song. Shuffle, repeat one and repeat all.
- **Your whole library:** Home, Search (songs, artists, albums, playlists), Liked Songs, playlists, albums, artists, followed artists, saved podcasts list.
- **Playlists:** create, rename, change the description, drag to reorder songs, add or remove songs, follow and unfollow. Drag a song onto a playlist in the sidebar to add it.
- **Like and save** songs, albums and artists. Right-click any song for queue, playlist, artist, album and copy-link actions.
- **Lyrics** from Spotify where available, otherwise synced lyrics from LRCLIB. Click a line to jump there.
- **Waveform seek bar** drawn from the audio as it plays (and remembered next time), plus a spectrum analyser and an oscilloscope.
- **Full-screen Now Playing** with a moving album-art backdrop, big lyrics and visualisers.
- **Two layouts you can switch any time:** *Liquid Glass* (translucent panels over Windows Mica or Acrylic, your own accent colour, light or dark) and *Classic* (the familiar dark Spotify desktop layout).
- **Winamp mini player** with classic `.wsz` skins (or the built-in original skin), always on top.
- **Keyboard shortcuts and media keys** (listed in Settings).

## What it can't do (honest limits)

- **Spotify Premium is required** to play music. Browsing works without it.
- **No lossless.** Spotify only sends lossless audio to its own apps. 320 kbps Ogg Vorbis is the best any third-party player gets.
- **You need your own Spotify developer app** (free, about two minutes, steps below). Apps in Spotify's Development Mode only work for your own account and the few accounts you add under *User Management* in the dashboard.
- **Queue editing works when music plays on this computer.** On other devices Spotify's Web API only lets apps add to the queue, not reorder it.
- **Some Spotify features are closed to new developer apps:** Spotify-made playlists like Discover Weekly and Daily Mix, recommendations, and Spotify's own audio analysis. That's why the waveform is built from the sound itself and fills in as a song plays the first time.
- **Not yet:** Soloist playback, podcast episode playback, Windows Media Player `.wmz` skins, MilkDrop visualisations, macOS builds.

## Set up your Spotify developer app

1. Go to <https://developer.spotify.com/dashboard>, sign in and press **Create app**.
2. Give it any name and description.
3. Under **Redirect URIs** add exactly: `http://127.0.0.1:8989/login`
4. Tick **Web API**, agree to Spotify's developer terms, and save.
5. Open the app's **Settings** and copy the **Client ID**.

Paste the Client ID into Spotidwid's welcome screen (or later under **Settings → Spotify account**). It's saved only on your computer. If you build it yourself you can instead put it in a `.env` file in the repo folder as `SPOTIDWID_CLIENT_ID=...` (see `.env.example`).

Then:

- **Sign in** connects your library.
- **Set up playback** (in Settings, or the prompt in the corner) signs in a second time for the audio player itself. This sign-in uses the same client as Spotify's own desktop app, because that's the only way Spotify allows full-quality streaming.

Sign-ins are stored in Windows Credential Manager. Settings live in `%APPDATA%\com.dwidar.spotidwid\settings.json`, and the audio cache in `%LOCALAPPDATA%\com.dwidar.spotidwid` (up to 2 GB).

## Install on Windows

### Easiest: download the installer

Every push to `main` builds a Windows installer with GitHub Actions. Open the repo's **Actions** tab → the latest **Windows build** → **Artifacts** → `Spotidwid-Windows-installer`. Unzip it and run the `.exe` (or `.msi`). Windows SmartScreen may warn because the installer isn't code-signed; choose *More info → Run anyway*.

### Build it yourself

You need:

- [Rust](https://rustup.rs) (stable, with the MSVC toolchain; the installer offers Visual Studio Build Tools if missing — pick *Desktop development with C++*)
- [Node.js 22](https://nodejs.org)
- WebView2 (already on Windows 10 and 11)

Then in a terminal:

```powershell
git clone https://github.com/mdwidaar06/Spotidwid.git
cd Spotidwid
npm install
npm run tauri dev      # run it with live reload
npm run tauri build    # make an installer in src-tauri\target\release\bundle
```

The first build compiles librespot and takes a few minutes; later builds are quick.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| Space | Play or pause |
| Ctrl + → / ← | Next or previous song |
| Shift + → / ← | Skip forward or back 10 seconds |
| Ctrl + ↑ / ↓ | Volume |
| Ctrl + Shift + M | Mute |
| Ctrl + K or Ctrl + L | Search |
| Ctrl + S / Ctrl + R | Shuffle / repeat |
| Ctrl + Shift + Q / L | Queue / lyrics panel |
| Ctrl + Shift + F | Full-screen Now Playing |
| Ctrl + M | Winamp mini player |
| Alt + ← / → | Back / forward |
| Ctrl + , | Settings |

## How it's put together

```
src-tauri/src
  auth.rs      two PKCE sign-ins (your app for the Web API, the player for streaming), tokens in the OS keyring
  engine.rs    librespot session and player, preloading, transport, events to the UI
  queue.rs     the editable queue: Next in queue, context, shuffle, repeat (unit-tested)
  sink.rs      taps decoded audio on its way to the speakers
  analysis.rs  waveform peaks (cached per song), 64-band spectrum, oscilloscope
  lib.rs       Tauri commands, media keys, settings
src
  lib/         Web API client, player store, navigation, themes
  components/  title bar, sidebar, player bar, queue, lyrics, track list, menus
  views/       Home, Search, Library, Playlist, Album, Artist, Liked Songs, Now Playing, Settings
  skins/       .wsz loader and the Winamp-style mini player
  viz/         waveform, spectrum and oscilloscope
```

Checks: `npm run check`, `npx vitest run`, `cargo test --manifest-path src-tauri/Cargo.toml --lib`.

## Credits

See [THIRD_PARTY.md](THIRD_PARTY.md). Spotidwid is a personal project and isn't affiliated with Spotify or Apple.
