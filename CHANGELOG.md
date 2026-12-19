# Changelog

Each version's section here becomes its release notes. Versions follow
[semantic versioning](https://semver.org): the last number goes up for fixes,
the middle one for new features.

## [0.6.0] - 2026-12-19

Touch support: on a touchscreen, Spotidwid now works the way a phone app does.

### New
- **Tap.** A tap clicks where your finger landed, with a soft ripple. Tap
  twice on a song to play it, as with a double click.
- **Scroll with a finger.** Drag any list or page to scroll it. A flick keeps
  it going and slows to a stop. Put a finger down to stop it, and that touch
  doesn't click anything. When a scroll starts, the press under your finger is
  called off, so scrolling past a song never presses its button.
- **Hold.** Hold a song for half a second and a ring fills around your
  finger. Lift it to open the song's menu, or move it to drag the song into a
  playlist, the queue or another place in the list, as with the mouse.
- **Swipe to skip.** Swipe the song in the player bar, or the big cover in Now
  Playing and full screen, to the left for the next song and to the right for
  the previous one. It follows your finger and springs back if you let go
  early.
- **Things that follow your finger.** The volume and seek bars, the player
  bar's buttons, hold-to-confirm buttons, the pull-down panels and the title
  bar react the moment you touch them, without waiting to see if you mean to
  scroll.
- **Rubber band.** At the end of a list the page stretches under your finger
  and springs back when you let go.
- No hover highlight is left behind where a finger lifted. The mouse and
  touch can be used side by side; moving the mouse brings its hover back.
- Windows sends every touch a second time as a mouse click. Those copies are
  ignored, so a tap never counts twice.
- With Motion off the ripples and rings aren't drawn and a swiped song
  doesn't slide (it still skips); everything else works the same.

### Fixed
- In 0.5.2 the shadow of the 3-D cover darkened the song's name and artist
  in Now Playing. It is drawn under them again.

## [0.5.2] - 2026-12-19

Lyrics that flow, a choice of where the bass sits, and drag and drop that
puts songs where you hold them.

### New
- **Lyrics that flow.** The lyrics glide to the next line on a spring, the
  lines below trailing a moment behind each other. Lines further from the
  one being sung are softly out of focus. The sung line lights up as it
  plays: a shine with a glint in the app's colour runs along it and carries
  over onto its next row, then hands the light to the next line. It follows
  the song and holds still when paused. Settings → Performance → Low keeps
  the shine but drops the blur and glow.
- **Bass in the middle or on the left.** Settings → Visualiser → Bass: Middle
  (as before, treble at both edges) or Left, running up to the treble on the
  right. It applies to Liquid, Bars and Spectrum, behind and in front.

### Fixed
- Dragging a song in the queue or on a playlist page now drops it in the
  gap nearest the pointer: the lower half of a row puts it below, the upper
  half above. Before, it always went above the row under the pointer, so
  moving a song down meant dragging it a row too far.
- The 3-D cover's Carousel, Swipe and Cube changes no longer reach outside the
  Now Playing panel, and the cover's shadow fades out at the top instead of
  stopping at a hard edge.

## [0.5.1] - 2026-12-19

### Fixed
- The player bar's contents sat at its top edge, with a wide gap below the
  seek bar. They are centred in the bar now.

## [0.5.0] - 2026-12-19

Make it yours: your own colours, new visualiser and cover styles, and motion
that ties the interface together, drawn for less work.

### New
- **Colours** (Settings → Colours). Take the colours from the song's cover or
  pick your own: ten swatches or any hex code. The background can use the
  cover's own colours, shades of one colour, two colours or always three.
  Sliders set the colour strength, how frosted the glass is, how solid the
  panels are and how fast the gradient flows. Highlights, buttons and
  visualisers follow your colour.
- **Visualiser styles** for the player: Liquid, Bars and Spectrum, behind the
  player bar, in front of it, or both.
- **Three new spectrum styles** for Now Playing and the full-screen view:
  Dots (an LED meter), Wave and Radial, alongside Bars, Mirrored and Glow.
  Every style takes the app's colour: yours, the album's, or the standard rose.
- **A 3-D album cover.** Settings → Album cover: Flat, or Tilted to the side
  over a glossy reflection, like an old iPod. Settings → Cover change sets how
  it moves to the next song: Fade (like automix), Carousel, Swipe, or a Cube
  that turns to the next song's face. Going back runs each one the other way.
- **A full-screen view that rises out of the player bar** and sinks back into it.
- **Panels that slide.** The queue, lyrics, Now Playing and friend activity
  slide in from the edge while the page makes room, and switching between
  them lifts the new one into place.
- **Pages, the next song and notifications rise into place**, with the same
  light motion. All of it follows Settings → Motion.

### Faster
- The glass and gradient shader does about a third of the work per blur
  sample, with the same picture.
- The new cover and spectrum styles ask for frames only while something
  moves, keep at most six covers on the GPU (about 13 MB), and draw the parts
  that don't move once.

### Fixed
- The Home button, and every other way to a page, now leaves the full-screen
  view.
- Switching panels no longer opens the new one at the old one's scroll
  position.
- Once the Settings page was scrolled, the highlight on each choice
  disappeared. Glass is now drawn where it shows in scrolled lists and in the
  full-screen view.
- A setting saved by a newer version no longer resets all your settings when
  you go back to an older one: only that one setting falls back.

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
