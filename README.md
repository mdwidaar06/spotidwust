<p align="center"><img src="public/logo.svg" width="96" alt="Spotidwid logo"></p>

<h1 align="center">Spotidwid</h1>

<p align="center">A fast, good-looking Spotify player for Windows, macOS and Linux.</p>

<p align="center">
  <a href="https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Setup-x64.exe"><img alt="Download for Windows" src="https://img.shields.io/badge/Download-Windows-e11d48?style=for-the-badge"></a>
  <a href="https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-macOS.dmg"><img alt="Download for macOS" src="https://img.shields.io/badge/Download-macOS-e11d48?style=for-the-badge"></a>
  <a href="https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-x86_64.AppImage"><img alt="Download for Linux" src="https://img.shields.io/badge/Download-Linux-e11d48?style=for-the-badge"></a>
</p>

<p align="center">
  <a href="https://github.com/mdwidaar06/spotidwust/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/mdwidaar06/spotidwust?label=latest&color=e11d48"></a>
  <a href="https://github.com/mdwidaar06/spotidwust/actions/workflows/native-ci.yml"><img alt="Native CI" src="https://github.com/mdwidaar06/spotidwust/actions/workflows/native-ci.yml/badge.svg?branch=native-iced"></a>
</p>

A Spotify desktop player in the spirit of [Spotifast](https://github.com/crmne/spotifast): a queue you can drag around, the best audio quality Spotify gives third-party players, four looks to choose from (Liquid Glass, Acrylic, Material and Clean), and a live waveform.

Native Rust ([iced](https://iced.rs) and librespot), with no webview, so it starts quickly and uses little memory. The port from the original Tauri + Svelte app (still in `src-tauri/` and `src/`) is going step by step; [docs/NATIVE.md](docs/NATIVE.md) says what's done.

![The four looks: Liquid Glass, Acrylic, Material and Clean](docs/native/looks.jpg)

<p align="center"><sub>Liquid Glass, Acrylic, Material and Clean, each with its right-click menu (demo songs and covers). <a href="docs/NATIVE.md#screenshots">More pictures</a></sub></p>

## Download

| System | Download |
|---|---|
| **Windows 10 and 11** | [Installer (.exe)](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Setup-x64.exe) · [Portable, no install (.exe)](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Portable-x64.exe) |
| **macOS 11 or later** (Apple Silicon and Intel) | [Disk image (.dmg)](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-macOS.dmg) |
| **Linux** (x86-64) | [AppImage](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-x86_64.AppImage) · [Debian / Ubuntu (.deb)](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-amd64.deb) |

These links always give the newest version. Release notes, older versions and SHA-256 checksums are on the [Releases page](https://github.com/mdwidaar06/spotidwust/releases).

**First launch:**

- **Windows** may show *Windows protected your PC*. Choose **More info → Run anyway**. Until the installers are code-signed it says *Unknown publisher*; check the `.sha256` checksum if you want to be sure the file is ours. Signed or not, SmartScreen can warn about a new version until enough people have run it. [SETUP-WINDOWS.md](SETUP-WINDOWS.md#windows-warnings) explains more.
- **macOS** may say it can't check the app for malicious software. Open **System Settings → Privacy & Security** and press **Open Anyway** (on macOS 14 and earlier, right-click the app and choose **Open**).
- **Linux:** make the AppImage executable first (`chmod +x Spotidwid-Linux-x86_64.AppImage`), or install the .deb with `sudo apt install ./Spotidwid-Linux-amd64.deb`.

## What it does

- **Plays music on this computer** at up to 320 kbps through librespot, with gapless playback and optional volume normalisation.
- **Or plays through Spotify Soloist**, Spotify's own Spotify Connect player for desktops, if you prefer ([how](SETUP-WINDOWS.md#spotify-soloist-optional-playback-engine)).
- **Controls your other devices** (phone, speakers, the Spotify app) and moves playback between them.
- **A real, editable queue.** Drag songs to reorder them, drag between *Next in queue* and *Next from* the current playlist, remove songs, clear the queue, jump to any song. Shuffle, repeat one and repeat all.
- **Your whole library:** Home, Liked Songs, playlists, albums, followed artists, podcasts and Your Episodes, with filter and sort.
- **Search** for songs, artists, albums, playlists, podcasts and episodes, with a top result, *Show more* paging, recent searches, and pasted `open.spotify.com` links opening straight away.
- **Artist pages:** popular songs, latest release, the full discography (albums, singles and EPs, compilations, appears on), follow, play or shuffle everything.
- **Podcasts:** show pages with every episode, newest or oldest first, resume points, follow, play episodes, save episodes.
- **Your top music:** top artists and songs for the last 4 weeks, 6 months or year.
- **Playlists:** create, rename, change the description and cover picture, make public, private or collaborative, delete, drag to reorder, sort, add or remove songs, search for songs to add, follow and unfollow. Drag a song onto a playlist in the sidebar to add it.
- **Like and save** songs, albums, artists, podcasts and episodes. Right-click a song, a playlist, an album, an artist, a podcast, a row of the queue or the song playing for play, queue, like or save, playlist, go-to and copy-link actions.
- **Sleep timer** (5 to 90 minutes, or the end of the song).
- **Tray icon and the Windows media overlay:** play, pause and skip from the tray, the volume flyout, the lock screen, media keys and headset buttons; optionally keep playing in the tray when you close the window, and get a notification when the song changes.
- **Lyrics** from Spotify where available, otherwise synced lyrics from LRCLIB. Click a line to jump there. Lines that only have a start time light up whole; where words are timed, they light word by word. Choose how they move, their size, alignment, focus and source in Settings → Lyrics, with a preview.
- **Waveform seek bar** drawn from the audio as it plays (and remembered next time), plus a spectrum analyser and an oscilloscope.
- **Full-screen Now Playing** with a moving album-art backdrop, big lyrics and visualisers.
- **Four looks you can switch any time** (Settings → Look → Surfaces): *Liquid Glass*, where the player bar and menus bend and blur the lists, covers and text under them; *Acrylic*, a frosted blur like Windows' own; *Material*, round shapes in shades taken from the cover; and *Clean*, flat panels over the same moving background.
- **Deliberate motion:** a liquid heart for likes, a magnetic play button, highlight pills that glide between options, menus that grow from where you clicked, hold-to-confirm for things you can't undo, buttons that turn into progress and a tick, staggered lists, springy side panels, and drag-anywhere queue reordering where the row tilts as you move it. All of it switches off with Motion (Settings → App) or your computer's own reduced-motion setting.
- **Album colour, gently:** the player bar, its full-width liquid visualiser and the Now Playing visualisers take the colour of the cover; the rest of the window gets only a faint, slowly drifting hue of it.
- **10-band equalizer** for the built-in player, with 15 presets, a live response curve and a preamp (Settings → Sound).
- **Make it yours** (Settings → Look and Player): seven themes that set everything at once, each shown as a picture of the window (Liquid Glass, Acrylic, Material, Clean, Aurora, Stage, Arcade), a *Surprise me* button, and a place for your own mix. Or pick each style yourself: four typefaces (your computer's own, Google Sans, Rounded, Pixel), four backgrounds, six visualisers for the player bar, six seek bars, nine spectrum styles, a flat or tilted 3-D cover, any accent colour or the cover's, and finer settings for colour strength, blur, panel opacity and speed. Also a library sidebar that folds away (Ctrl B).
- **Winamp mini player** with classic `.wsz` skins (or the built-in original skin), always on top. Its text uses the skin's own letters, or a built-in pixel font.
- **Keyboard shortcuts and media keys** (listed in Settings).

## What it can't do (honest limits)

- **Spotify Premium is required** to play music. Browsing works without it.
- **No lossless.** Spotify only sends lossless audio to its own apps. 320 kbps Ogg Vorbis is the best any third-party player gets.
- **You need your own Spotify developer app** (free, about two minutes, steps below). Apps in Spotify's Development Mode only work for your own account and the few accounts you add under *User Management* in the dashboard.
- **Queue editing works when music plays on this computer.** On other devices Spotify's Web API only lets apps add to the queue, not reorder it.
- **Some Spotify features are closed to new developer apps:** Spotify-made playlists like Discover Weekly and Daily Mix, recommendations, related artists, browse categories and Spotify's own audio analysis. In February 2026 Spotify also removed artist top tracks and new releases for new apps and renamed several endpoints. Spotidwid tries the current endpoints first and falls back to the older ones, builds *Popular* from search when it has to, and hides sections Spotify won't answer. The waveform is built from the sound itself and fills in as a song plays the first time.
- **Spotidwid doesn't appear in your phone's device list** when it uses the built-in player; control it from the computer. (With Soloist it does, as a Spotify Connect device.)
- **With Soloist** the waveform, spectrum and queue reordering aren't available, because the audio is played by Soloist rather than Spotidwid.
- **Not yet:** Windows Media Player `.wmz` skins, MilkDrop visualisations.

## Setting up on Windows

**Step-by-step instructions, including troubleshooting: [SETUP-WINDOWS.md](SETUP-WINDOWS.md).** The short version follows.

## Set up your Spotify developer app

1. Go to <https://developer.spotify.com/dashboard>, sign in and press **Create app**.
2. Give it any name and description.
3. Under **Redirect URIs** add exactly: `http://127.0.0.1:8989/login`
4. Tick **Web API**, agree to Spotify's developer terms, and save.
5. Open the app's **Settings** and copy the **Client ID**.

Paste the Client ID into Spotidwid's welcome screen. It's saved only on your computer. You can instead put it in a `.env` file as `SPOTIDWID_CLIENT_ID=...` (see `.env.example`).

### Secrets stay on your computer

Spotidwid doesn't need your app's Client Secret (it signs in with PKCE). If you want to use one anyway, or you use the Soloist engine and need its API key (which you can also save in **Settings → Sound → Playback engine**), put them in a `.env` file next to `spotidwid.exe`, in `%APPDATA%\com.dwidar.spotidwid\`, or in the repo folder when running from source (values saved in the old Tauri version's Settings, in Windows Credential Manager, still work):

```
SPOTIDWID_CLIENT_SECRET=...
SOLOIST_API_KEY=...
```

`.env` is in `.gitignore`. Secrets are never written to `settings.json`, logs or the repository.

Then:

- **Sign in** connects your library.
- **Set up playback** (in Settings, or the prompt in the corner) signs in a second time for the audio player itself. This sign-in uses the same client as Spotify's own desktop app, because that's the only way Spotify allows full-quality streaming.

Sign-ins are stored in Windows Credential Manager. Settings live in `%APPDATA%\com.dwidar.spotidwid\settings.json`, and the audio cache in `%LOCALAPPDATA%\com.dwidar.spotidwid` (up to 2 GB).

## Install on Windows

### Easiest: download the installer

Use the links under [Download](#download). Each tagged version is built for Windows, macOS and Linux by GitHub Actions and published on the [Releases page](https://github.com/mdwidaar06/spotidwust/releases).

### Build it yourself

You need [Git](https://git-scm.com), [Rust](https://rustup.rs) (stable; on Windows the MSVC toolchain and Visual Studio Build Tools with *Desktop development with C++*). No Node.js and no webview. On Linux, also the libraries listed in [docs/NATIVE.md](docs/NATIVE.md).

```sh
git clone -b native-iced https://github.com/mdwidaar06/spotidwust.git
cd spotidwust
cargo run --release -p spotidwid     # build and start it
```

The first build compiles librespot and takes a few minutes; later builds are quick. To make the installers yourself, see [docs/RELEASING.md](docs/RELEASING.md#building-installers-locally). [SETUP-WINDOWS.md](SETUP-WINDOWS.md) has the Windows steps with winget.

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
crates/core    the player without its interface: sign-in, librespot, the queue, equalizer, waveforms,
               Spotify's Web API, lyrics, settings and secrets
crates/app     the interface, in iced: pages, player bar, menus, the looks and themes (ui/theme.rs), the glass
               and the backdrop (gfx/), lyrics (ui/lyric.rs), the pop-out and Winamp players
vendor         iced's renderer with one small change, so glass can see what is under it
packaging      installers for Windows, macOS and Linux
docs           NATIVE.md (how it all works), TESTING.md (a checklist), RELEASING.md
src-tauri, src the original Tauri + Svelte app
```

Checks: `cargo clippy --workspace --all-targets` and `cargo test --workspace`. `SPOTIDWID_DEMO=1` starts the app with made-up music, without signing in.

## Credits

See [THIRD_PARTY.md](THIRD_PARTY.md). Spotidwid is a personal project and isn't affiliated with Spotify or Apple.
