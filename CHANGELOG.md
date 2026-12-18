# Changelog

Each version's section here becomes its release notes. Versions follow
[semantic versioning](https://semver.org): the last number goes up for fixes,
the middle one for new features.

## [0.4.0] - 2026-12-18

A livelier, more complete player: the waveform is the song's own, the player bar
does what Spotify's does, and the interface moves with a light touch.

### New
- **A real waveform.** The seek bar shows the loudness of the whole song,
  measured from the audio itself, and remembers it for next time. Turning the
  volume down no longer flattens it.
- **A fuller player bar.** The song title and each artist are links. Click the
  length to see the time left. Podcasts get back 15 and forward 15 seconds.
  A ring turns on the play button while a song takes a moment to start.
- **Friend activity and an account menu.** The person button in the title bar
  shows what your friends are listening to; your avatar opens your account,
  profile, settings and sign out (hold to confirm).
- **Spotify Soloist.** Choose the playback engine in Settings, with the
  Soloist API key kept in your system's keyring.
- **Play controls in the Windows taskbar preview:** Previous, Play/Pause and Next.
- **A visualiser in front of the player**, as well as behind it, or both
  (Settings → Visualiser).
- **Search starts as a small pill** in the title bar and opens when you click
  it or press Ctrl K.
- **Motion that feels physical but stays out of the way:** a rubber band at
  the ends of lists, springy switches, selection pills that glide between
  options, and songs that rise in when a list loads.
- **Settings → Motion: System, On or Off.** System follows your computer's
  reduced-motion setting; On animates even when it asks for less.

### Fixed
- Menus in the Clean look stand out from the page, with a clearer edge, a
  deeper shadow and a visible hover.
- The sidebar's hover in the Glass look was a bright white pill that made the
  label hard to read.
- The time beside the seek bar is easier to read over album colours.
- Library and search lists line up with the page title.
- Friend activity loads as soon as its panel opens.
- With Soloist chosen, the player bar no longer says playback isn't set up.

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
