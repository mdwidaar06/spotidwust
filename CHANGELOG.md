# Changelog

Each version's section here becomes its release notes. Versions follow
[semantic versioning](https://semver.org): the last number goes up for fixes,
the middle one for new features.

## [0.3.0] - 2026-12-18

The native Spotidwid: rebuilt in Rust with iced, with no webview. It starts
quickly, uses little memory and does nothing while idle.

### New
- Installers for Windows, macOS and Linux, and a portable Windows exe. The
  Windows installer has a licence page, Start menu and desktop shortcuts, and
  an uninstaller that can also remove your settings. It replaces the old 0.2
  version for you.
- Two looks you can switch any time: Glass, with translucent panels over a
  slowly drifting album-colour gradient, and Clean, a flat Spotify-style layout.
  Low, Balanced and Rich performance settings.
- A pop-out player: a small window with the controls and the waveform. The
  queue and lyrics pull down from it, and you can drag songs between it and the
  main window.
- A Winamp-style mini player with classic `.wsz` skins.
- Liked Songs works like any other playlist. Spotify's add button and a "Save
  in" picker are included, and you can drag songs into playlists by name.
- The queue, lyrics and Now Playing panels, a full-screen view, a spectrum and
  an oscilloscope, a 10-band equalizer, a sleep timer, and the devices menu.
- A tray icon, media keys and the system media overlay, notifications, and all
  the old keyboard shortcuts (press ? to see them).

### Fixed
- One click on a song's play button plays it. It used to take a double click.
- The seek bar and the clock wait until the music has really started. They used
  to run while a song was still loading, or when it never started.
