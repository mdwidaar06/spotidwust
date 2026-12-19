# Testing Spotidwid on your PC

A checklist for going through everything by hand. Tick a box when a check
works. When one doesn't, note what you did, what you expected and what
happened (a screenshot helps), plus your Windows version and screen scale.

Section 12, **New in 0.6.0**, covers touch, the big change in this version.
Sections marked **New in 0.5.2** and **New in 0.5.0** cover the updates
before it; the rest checks that nothing older broke.

## 1. Install and update

- [ ] Download `Spotidwid_*_x64-setup.exe` from the latest release and run it.
  It installs over the old version without asking you to uninstall first.
- [ ] Settings → the version under the title shows the new number.
- [ ] Your settings survived the update: look, colours, panel, volume and the
  page you were on.
- [ ] The Start menu and desktop shortcuts open the app.
- [ ] Launch it a second time: the running window comes forward, and no
  second copy opens.
- [ ] (Optional) The portable `.exe` from the release runs without installing.

## 2. Sign-in and playback

- [ ] Sign in, or check that you're still signed in.
- [ ] Double-click a song: it plays. One click on a row's play button also plays it.
- [ ] Space pauses and plays. The seek bar and clock only move while music
  really plays.
- [ ] Next and previous work, from the buttons and with Ctrl → and Ctrl ←.
- [ ] Shuffle and repeat toggle, and they still apply after you skip a song.
- [ ] Volume: drag it, use the wheel over it, middle-click the speaker to mute.
- [ ] While a song takes a moment to start, a ring turns on the play button.

## 3. Player bar

- [ ] The seek bar shows the song's own waveform. Click and drag in it to seek.
- [ ] Right-click the seek bar to switch it to Peaks, Dots, Off and back to Waveform.
- [ ] Click the song's length: it shows the time left. Click again for the length.
- [ ] The song title and each artist name are links to their pages.
- [ ] On a podcast, back 15 and forward 15 appear and work.
- [ ] The + button saves the song, then lets you pick playlists ("Save in").

## 4. Pages and search

- [ ] Home loads, with your greeting and recent items.
- [ ] Click the search pill (or press Ctrl K): it opens wide. Type something,
  then click away with it empty: it folds back to a pill.
- [ ] Search results: songs, artists, albums, playlists, podcasts.
- [ ] Your Library: filters, sorting, and the list scrolling smoothly at any length.
- [ ] Liked Songs opens like a playlist and plays.
- [ ] Artist, album, show and episode pages open from links and look right.
- [ ] Back and forward: the title-bar arrows, Alt ← / →, and your mouse's side buttons.
- [ ] Each page remembers how far down you scrolled.

## 5. Playlists — **New in 0.5.2: drops land where you hold them**

- [ ] On one of your playlists, drag a song down and hold it over the lower
  half of the next song: the line shows below that song, and letting go puts
  it there. Over the upper half, the line and the drop go above.
- [ ] Drag a song below the last song: it moves to the end.
- [ ] Drag a song by its name onto a playlist in the sidebar: it's added.
- [ ] Drag a song onto the queue.
- [ ] Make a playlist, rename it, change its description and cover, delete it
  (hold to confirm).
- [ ] Right-click a song: the menu has the expected actions, and each works.

## 6. The panels on the right — **New in 0.5.0: they slide**

- [ ] Open the queue (the queue button or Ctrl Shift Q): it slides in from the
  right edge, and the page beside it narrows smoothly.
- [ ] Close it: it slides back out, and the page widens.
- [ ] With the queue open, open lyrics (Ctrl Shift L): the lyrics rise into
  place in the same panel, starting at the current line, not at the queue's
  scroll position.
- [ ] Now Playing and friend activity open and switch the same way.
- [ ] The queue: drag rows to reorder, remove a song, Clear queue, Save as playlist.
- [ ] **New in 0.5.2:** in the queue, hold a dragged song over the lower half
  of a row: the line shows below it and the song lands there. The upper half
  drops above.
- [ ] Lyrics follow the song, and clicking a line seeks to it.
- [ ] **New in 0.5.2:** as the song moves to the next line, the lyrics glide
  rather than jump, and the lines below catch up a moment later.
- [ ] **New in 0.5.2:** the sung line lights up from left to right with a
  small glint in the app's colour; on a line that wraps, the shine carries
  on onto its second row. Pause: the shine stops where it is.
- [ ] **New in 0.5.2:** lines further from the sung one look softly blurred,
  not doubled or outlined. Settings → Performance → Low: no blur.

## 7. Full-screen view — **New in 0.5.0**

- [ ] Click the full-screen button (or Ctrl Shift F): the view rises out of
  the player bar, growing as it lifts, with a soft shadow along its top edge.
- [ ] Close it with the chevron, Esc or the button again: it sinks back into
  the player bar.
- [ ] **The Home button works in full screen** (it used to do nothing). Search
  and the sidebar pages also leave full screen.
- [ ] The Lyrics, Spectrum and Oscilloscope tabs all work in full screen.

## 8. Colours — **New in 0.5.0**

Settings → Colours, in the Glass look:

- [ ] Colours from: **Album** follows each song's cover; **Custom** uses a
  colour you pick.
- [ ] Custom: click each of the ten swatches. The background, highlights,
  buttons and visualisers all change to it.
- [ ] Custom: type a hex code such as `#1ed760` in the box: it applies as
  soon as the code is complete.
- [ ] Gradient colours: **Auto** (what the cover has), **1** (shades of one
  colour), **2** and **3** (three distinct colours). Try each on a few covers.
- [ ] Colour strength: from faint to strong.
- [ ] Blur: menus, popovers and the player bar go from clear glass to very frosted.
- [ ] Panel opacity: the panels go from see-through to nearly solid.
- [ ] Flow speed: the gradient drifts faster or slower; all the way left holds it still.
- [ ] Use album colours (Album only): highlights take the album's colour too.
- [ ] Pulse with the bass: the gradient swells on the beat.
- [ ] Restart the app: every choice is kept.
- [ ] Switch to the Clean look and back: Clean stays flat, and Glass gets
  your colours back.

## 9. Visualisers — **New in 0.5.0: styles**

- [ ] Settings → Visualiser: Off, Behind, In front, Both.
- [ ] Visualiser style: **Liquid**, **Bars** and **Spectrum**. Try each with
  Behind, In front and Both.
- [ ] **New in 0.5.2:** Bass: **Middle** puts the tallest bars in the centre,
  **Left** at the left edge running down to the treble on the right. Try it
  with each style, behind and in front.
- [ ] Nothing is drawn while paused. It fades in when music plays.
- [ ] The Now Playing panel and the full-screen Spectrum tab use the app's
  colour: your custom colour, or the album's with "Use album colours" on.
- [ ] Spectrum style (Now Playing and the full-screen Spectrum tab): **Bars**,
  **Mirrored**, **Glow**, and the new **Dots** (an LED meter), **Wave** (a
  smooth curve) and **Radial** (bars round a ring; a half ring in the panel).
  Each follows the app's colour.

## 10. Album cover in 3-D — **New in 0.5.0**

Settings → Album cover and Cover change. Open Now Playing (click the cover in
the player bar), then try full screen too.

- [ ] Album cover **Flat**: looks like before, a rounded cover with a soft shadow.
- [ ] Album cover **Tilted**: turned to the side over a glossy reflection, like
  an old iPod. Switching between Flat and Tilted turns the cover smoothly.
- [ ] Cover change **Fade**: the old cover shrinks and fades as the next grows in.
- [ ] **Carousel**: the covers slide along, the neighbours showing at the edges.
  **New in 0.5.2:** they stay inside the Now Playing panel, never over the
  page beside it, and the shadow above the cover fades out softly.
- [ ] **Swipe**: the old cover flicks off sideways and the new one follows.
- [ ] **Cube**: the covers are faces of a cube that turns to the next song.
- [ ] For each, press Next and Previous: Previous runs it the other way.
- [ ] Clean look: the reflection and shadow are softer, and the changes still work.
- [ ] Motion Off: the cover swaps at once and doesn't move.

## 11. Look, motion and performance

- [ ] Look: Glass and Clean both look right on every page.
- [ ] Motion: System follows Windows' "Animation effects" setting (Settings →
  Accessibility → Visual effects). On animates anyway; Off stops all motion,
  including the new slides and the full-screen rise.
- [ ] Performance: Low (no blur, drift or ambient visualisers), Balanced and Rich.
- [ ] The ends of long lists have a slight rubber-band bounce.
- [ ] Scroll down Settings: each choice keeps its highlight (it used to
  vanish once the page was scrolled).

## 12. Touch — **New in 0.6.0**

On a touchscreen PC or a tablet. Use a finger, not a pen or the mouse.

- [ ] Tap a song: it's selected, with a soft ripple under your finger. Tap
  buttons, tabs and the sidebar: each works with one tap, never twice.
- [ ] Tap a song twice quickly: it plays.
- [ ] Drag a long playlist up and down with a finger: it follows you, with no
  song pressed or selected on the way.
- [ ] Flick it: it keeps going and slows to a stop. Touch it while it moves:
  it stops, and nothing under your finger is clicked.
- [ ] Pull past the top or bottom of a list: it stretches under your finger and
  springs back when you let go.
- [ ] Hold a song still: a ring fills around your finger. Lift it: the song's
  menu opens.
- [ ] Hold a song, then move it onto a playlist in the sidebar: it's added.
  Hold one in the queue and move it up or down: it moves there.
- [ ] Swipe the song's name in the player bar to the left: the next song
  plays. To the right: the previous one. A short, slow swipe springs back and
  doesn't skip.
- [ ] Open Now Playing and swipe the big cover both ways. Try full screen too.
- [ ] Drag the volume and seek bars: they follow your finger at once. Tap Play,
  Next and the other player buttons.
- [ ] Hold a hold-to-confirm button (sign out, for example): it fills while you
  hold.
- [ ] Drag the window by its title bar with a finger. Tap the minimise,
  maximise and close buttons.
- [ ] Nothing stays highlighted where your finger was. Move the mouse
  afterwards: hover comes back as usual.
- [ ] The pop-out player (Ctrl Shift P) takes touch the same way.
- [ ] Motion Off: no ripples or rings, and swiping still skips.
- [ ] Mouse, touchpad and keyboard behave exactly as before.

## 13. Other windows

- [ ] The pop-out player (Ctrl Shift P): controls and the waveform work, the
  queue and lyrics pull down, it stays on top when pinned, and it remembers
  where you put it.
- [ ] Drag songs between the pop-out player and the main window.
- [ ] The mini player (Ctrl M): load a Winamp `.wsz` skin, change its size with
  Ctrl D, and try Z X C V B.

## 14. Windows integration

- [ ] Hover over Spotidwid in the taskbar: the preview shows Previous,
  Play/Pause and Next buttons, and they work.
- [ ] Media keys and headset buttons work with the app in the background.
- [ ] The Windows media overlay (volume flyout) shows the song and its controls.
- [ ] The tray icon: its menu works. With "close to tray" on, closing the
  window hides it in the tray.
- [ ] Song-change notifications, if they're turned on.

## 15. Devices, sleep timer, equalizer, engine

- [ ] The devices menu lists your Spotify devices. Switching plays there, and
  the visualisers stop because the audio isn't here.
- [ ] The sleep timer pauses at the end.
- [ ] The equalizer: presets and bands change the sound; Flat resets.
- [ ] Settings → Engine: switch to Spotify Soloist (needs the Soloist exe and
  key) and back to Built-in.

## 16. Account and friends

- [ ] Your avatar: the menu shows your account, profile, settings and sign out
  (hold to confirm).
- [ ] The person button: friend activity lists what your friends play.

## 17. Shortcuts

- [ ] Press ? and try each shortcut on the list.

## 18. Speed and resources

Open Task Manager (Ctrl Shift Esc) → Details or Processes:

- [ ] Idle, paused, window open: CPU stays at about 0%.
- [ ] Minimised while playing: CPU near 0%. Nothing draws while it's hidden.
- [ ] Playing with a visualiser: note the CPU and GPU figures. They should be
  modest, and no higher than 0.4.0 at the same settings.
- [ ] Memory: about 40–80 MB in normal use.
- [ ] Animations stay smooth: panels sliding, full-screen rise, selectors gliding.

## 19. Things only a real account can check

- [ ] Liked Songs: saving and removing a song from anywhere shows up there right away.
- [ ] "Save in": adding and removing a song from several playlists at once.
- [ ] Browse pages: an artist with lots of releases, a long podcast, your top
  music and Your Episodes.
- [ ] Friend activity with friends who are listening right now.
- [ ] The waveform on songs that are cached from earlier listening.
