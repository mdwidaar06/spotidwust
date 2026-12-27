<p align="center"><img src="crates/app/assets/logos/groove-light.svg" width="96" alt=""></p>

<h1 align="center">Spotidwid</h1>

<p align="center">A light, good-looking Spotify player for Windows, Mac and Linux.</p>

<p align="center">
  <a href="https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Setup-x64.exe"><img src="docs/pictures/get-windows.svg" height="60" alt="Download for Windows"></a>
  <a href="https://github.com/mdwidaar06/spotidwust/releases/download/v0.7.12/Spotidwid-macOS.dmg"><img src="docs/pictures/get-mac.svg" height="60" alt="Download for Mac"></a>
  <a href="https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-x86_64.AppImage"><img src="docs/pictures/get-linux.svg" height="60" alt="Download for Linux"></a>
</p>

<p align="center"><img src="docs/pictures/player.webp" width="900" alt="Spotidwid playing a song: the list, the big cover with its visualiser, and the player bar"></p>

## Install

| | |
|---|---|
| **Windows** 10 and 11 | **[Download the installer](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Setup-x64.exe)** and open it. Or get the [portable version](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Portable-x64.exe): one file, nothing to install. |
| **Mac** (macOS 11 or later) | **[Download the disk image](https://github.com/mdwidaar06/spotidwust/releases/download/v0.7.12/Spotidwid-macOS.dmg)**, open it, and drag Spotidwid to Applications. |
| **Linux** (x86-64) | **[AppImage](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-x86_64.AppImage)** (make it executable first), or the **[.deb](https://github.com/mdwidaar06/spotidwust/releases/latest/download/Spotidwid-Linux-amd64.deb)** for Debian and Ubuntu. |

The first time, your computer warns you that it doesn't know the app. It isn't signed yet, because a certificate costs
money.

- **Windows:** click **More info**, then **Run anyway**.
- **Mac:** open **System Settings → Privacy & Security** and click **Open Anyway**.

After that, Spotidwid can look for new versions by itself and install them.

## Connect your Spotify

You need **Spotify Premium**, and a free key that Spotify gives to everyone who uses a player like this one. It takes two
minutes, once.

1. Go to [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard), sign in, and click **Create app**.
   Any name and description will do.
2. Under **Redirect URIs** add `http://127.0.0.1:8989/login`, tick **Web API**, and save.
3. Copy the **Client ID** into Spotidwid, and follow the two steps it shows you.

Stuck? The [step-by-step guide](SETUP-WINDOWS.md) shows every step, and what to do if something goes wrong.

## What it looks like

**Pick a look, or make your own.** A calm new design or the classic one, dark, light or the same as your system: glass, frosted, rounded or plain, eighteen themes, your own colours and fonts.

<img src="docs/pictures/themes.webp" width="900" alt="Seven of the eighteen themes">

<img src="docs/pictures/design.webp" width="900" alt="The classic design on the left, the new one on the right">

<img src="docs/pictures/light.webp" width="900" alt="The same window, dark and light">

<img src="docs/pictures/looks.webp" width="900" alt="The four looks: Liquid Glass, Acrylic, Material and Clean">

**Visualisers that move with the music.** In the player bar, beside your songs, or over the whole window. MilkDrop presets
work too.

<img src="docs/pictures/visualisers.webp" width="900" alt="Visualisers in the full-screen view">

<img src="docs/pictures/new.webp" width="900" alt="More visualiser styles: Fireworks, Tunnel, Particles and Record">

**Lyrics you can sing along to.** Click a line to jump to it.

<img src="docs/pictures/lyrics.webp" width="900" alt="Lyrics moving along with the song in the full-screen view">

**Small players.** One that floats over your other windows, and the classic Winamp, with your old skins.

<p>
  <img src="docs/pictures/popout.webp" width="49%" alt="The pop-out player with the queue">
  <img src="docs/pictures/winamp.webp" width="49%" alt="The Winamp player">
</p>

**And the rest of what you need:** your whole library, search, podcasts, a queue you can drag around, an equalizer, a
sleep timer, media keys, and playing on your other devices. [Everything it can do →](docs/GUIDE.md)

## Good to know

- It's light: about 30 MB on disk, and next to no processor time while it's paused or in the background.
- Music plays at up to 320 kbps. Spotify keeps lossless for its own players, such as Spotify Soloist, which Spotidwid can
  use too.
- Spotify's own playlists (Discover Weekly, Daily Mix) and its recommendations aren't open to other players.
- Your sign-in and your keys stay on your computer.

## More

[Everything it can do](docs/GUIDE.md) · [What's new](CHANGELOG.md) · [What's next](docs/PLAN.md) ·
[Older versions](https://github.com/mdwidaar06/spotidwust/releases) · [Build it yourself](docs/BUILDING.md)

Spotidwid is free and open source under the [MIT licence](LICENSE). It isn't made by Spotify or connected to it.
[Thanks to the projects it's built on.](THIRD_PARTY.md)
