# Testing Spotidwid on your PC

A checklist for going through everything by hand. Tick a box when a check
works. When one doesn't, note what you did, what you expected and what
happened (a screenshot helps), plus your Windows version and screen scale.

This page is for version 0.7.0. Sections 12 to 16, **New in 0.7.0**, cover
the four looks, themes, Settings in tabs, the new right-click menu, lyrics
and the Winamp player's letters. Section 17 covers touch (**New in 0.6.0**).
Steps marked **New in 0.5.2** cover the update before that; the rest checks
that nothing older broke.

Section 12 has the check that needs your eyes most: whether text stays readable
over the glass with bright covers, on your real graphics card.

## 1. Install and update

- [ ] Download `Spotidwid_*_x64-setup.exe` from the latest release and run it.
  It installs over the old version without asking you to uninstall first.
- [ ] Settings → App → About: Version shows the new number.
- [ ] Your settings survived the update: look, colours, panel, volume and the
  page you were on. The look you had is still chosen (Glass is now called
  Liquid Glass).
- [ ] The Start menu and desktop shortcuts open the app.
- [ ] Launch it a second time: the running window comes forward, and no
  second copy opens.
- [ ] **New in 0.7.0:** if the app ever closes by itself while starting, start
  it again: it opens without the graphics card, once, and a notice says so.
  Then send the file `spotidwid.old.log` from
  `%LOCALAPPDATA%\com.dwidar.spotidwid`.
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
- [ ] Right-click the seek bar: it moves to the next style, through Peaks,
  Dots, Blocks, Wavy and Line, and back to Waveform.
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
- [ ] Right-click a song: the menu has the expected actions, and each works
  (section 14 looks at the menu closely).

## 6. The panels on the right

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
- [ ] Lyrics follow the song, and clicking a line seeks to it. Section 15
  goes through how they move.

## 7. Full-screen view

- [ ] Click the full-screen button (or Ctrl Shift F): the view rises out of
  the player bar, growing as it lifts, with a soft shadow along its top edge.
- [ ] Close it with the chevron, Esc or the button again: it sinks back into
  the player bar.
- [ ] **The Home button works in full screen** (it used to do nothing). Search
  and the sidebar pages also leave full screen.
- [ ] The Lyrics, Spectrum and Oscilloscope tabs all work in full screen.

## 8. Colours

Settings → Look. Try these in the Liquid Glass look, then glance at the
others.

- [ ] Colours from: **Album** follows each song's cover; **Custom** uses a
  colour you pick (a row, Your colour, appears under it).
- [ ] Custom: click each of the ten swatches. The background, highlights,
  buttons and visualisers all change to it.
- [ ] Custom: type a hex code such as `#1ed760` in the box: it applies as
  soon as the code is complete.
- [ ] Pulse with the bass: the background swells on the beat. Off: it doesn't.
- [ ] Fold open **Fine-tune** (the row near the bottom). Gradient colours:
  **Auto** (what the cover has), **1** (shades of one colour), **2** and **3**
  (three distinct colours). Try each on a few covers.
- [ ] Colour strength: from faint to strong.
- [ ] Blur (only in Liquid Glass and Acrylic): menus, popovers and the player
  bar go from clear glass to very frosted.
- [ ] Panel opacity: the panels go from see-through to nearly solid.
- [ ] Flow speed: the background drifts faster or slower; all the way left
  holds it still.
- [ ] Album colours on buttons (Album only, and not in Material): highlights
  take the album's colour too.
- [ ] Change a slider, then press **Reset** beside Fine-tune: all four go back
  to where they started. Reset shows only after a change.
- [ ] Restart the app: every choice is kept.
- [ ] Switch to Clean and back: your colours come back with Liquid Glass.

## 9. Visualisers

Settings → Player.

- [ ] Player bar → Visualiser: Off, Behind, In front, Both.
- [ ] Visualiser style: **Liquid**, **Round bars**, **Flat bars**, **Blocks**,
  **Line** and **Ribbon**. Each tile is a picture of it. Try each with
  Behind, In front and Both. The row of styles is hidden while the
  visualiser is Off.
- [ ] Bass: **Middle** puts the tallest bars in the centre, **Left** at the
  left edge running down to the treble on the right. Try it with each style,
  behind and in front.
- [ ] Nothing is drawn while paused. It fades in when music plays.
- [ ] The Now Playing panel and the full-screen Spectrum tab use the app's
  colour: your custom colour, or the album's with "Album colours on buttons" on.
- [ ] Settings → Player → Now Playing → Spectrum: **Round bars**, **Flat
  bars**, **Mirrored**, **Glow**, **Blocks** (an LED meter), **Steps** (a
  stepped line), **Needles**, **Wave** (a smooth curve) and **Radial** (bars
  round a ring; a half ring in the panel). Each follows the app's colour.

## 10. Album cover in 3-D

Settings → Player → Now Playing: Album cover and Cover change. Open Now
Playing (click the cover in the player bar), then try full screen too.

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

## 11. Motion and performance

Settings → App.

- [ ] Motion: System follows Windows' "Animation effects" setting (Settings →
  Accessibility → Visual effects). On animates anyway; Off stops all motion,
  including the slides and the full-screen rise.
- [ ] Performance: Low (no blur, drift or ambient visualisers), Balanced and Rich.
- [ ] The ends of long lists have a slight rubber-band bounce.
- [ ] Scroll down Settings: each choice keeps its highlight (it used to
  vanish once the page was scrolled).

## 12. The four looks — **New in 0.7.0**

Settings → Look → Surfaces. Play a song while you try these, and look at the
Home page, a playlist, Settings and Now Playing in each look. Changing look
needs no restart.

- [ ] **Liquid Glass.** Open a long playlist and scroll it so rows, covers
  and text pass under the player bar. They show through the bar, bent along
  its rim and frosted in the middle. Open the right-click menu over text and
  covers: the same.
- [ ] **Needs your eyes most: readable text.** Play songs with bright covers
  (white, yellow, pale pink) and busy ones. In Liquid Glass and in Acrylic,
  look at the text over the player bar (title, artists, time) and in the
  menus (right-click menu, devices menu, account menu, Save in). Scroll
  bright covers and white text under them, turn Blur up and Panel opacity
  down (Fine-tune), and put the visualiser In front. All of it should stay
  easy to read. If something doesn't, note the look, the cover, the Blur and
  Panel opacity values, and your graphics card (Task Manager → Performance →
  GPU), and add a screenshot.
- [ ] Glass stays smooth while you scroll under the bar, move or resize the
  window, maximise it and restore it. Nothing flickers, tears or goes black
  for a moment. If your screen scale is above 100%, check that too.
- [ ] Blur (Fine-tune): at the left the glass is clear, at the right very soft.
- [ ] **Acrylic.** The same pieces are frosted evenly, with a tint and a fine
  grain, like Windows' own blur. Corners are small and lines are thin.
- [ ] **Material.** Corners are large and round. Panels, buttons and the
  player bar take shades from the cover, and change with each song. A
  button that is on turns from round to squarer. The row Album colours on
  buttons (Fine-tune) isn't shown. Menus are solid cards.
- [ ] **Clean.** Flat panels and thin lines, nothing blurred, and menus are
  solid cards. Behind them the background moves and pulses with the bass, and
  the visualiser shows, as in the other looks.
- [ ] Performance → Low: Liquid Glass and Acrylic stop showing what is under
  them and look like plain tinted surfaces. Back to Balanced: it returns.
- [ ] Motion Off: nothing glides, and the picture is the same.
- [ ] **Windows 11: rounded corners.** The main window has rounded corners
  when it opens, after it is maximised and restored, and after Ctrl M twice.
  The Winamp player itself stays square. (On Windows 10 nothing changes.)

## 13. Themes and Settings in tabs — **New in 0.7.0**

Settings.

- [ ] There are tabs under the title: **Look**, **Player**, **Lyrics**,
  **Sound** and **App**. Clicking one shows its page, scrolled to the top.
- [ ] Look → Themes: seven pictures (Liquid Glass, Acrylic, Material, Clean,
  Aurora, Stage, Arcade) and an eighth, **Yours**. Each picture is a small
  window in that theme, with its own background and player bar.
- [ ] Click each theme: the whole app changes at once (look, font, background,
  visualiser, seek bar, spectrum, cover, how lyrics move). The picture you
  clicked is marked.
  Material is set in Google Sans, Aurora in Rounded and Arcade in Pixel.
- [ ] A theme leaves your colours, motion, performance, Fine-tune sliders and
  the cover change as they were.
- [ ] **Surprise me**: each press gives a different mix, and the visualiser is
  never off. No theme is marked afterwards.
- [ ] **Yours**: before you change anything it says "Change any style to
  start one". Change one style (the seek bar, say): Yours is now marked and
  shows your mix. Click a theme: Yours still shows your mix, "A mix of your
  own". Click Yours: your mix is back.
- [ ] Press Surprise me a few times: Yours still holds your own mix, not a
  random one.
- [ ] Restart the app: the theme or mix is kept.
- [ ] Look tab: Surfaces has a note under it that changes with each look. Font
  shows System, Google Sans, Rounded and Pixel, each in its own letters. Click
  one: all the app's text changes. Names in another script still show.
- [ ] Look tab: Background is Flow, Aurora, Spotlight or Solid, and each
  changes the colours behind the window.
- [ ] Look tab: **Fine-tune** folds open and shut.
- [ ] Player tab: Seek bar, Visualiser style, Spectrum and (with the cover) the
  Album cover options show pictures of each choice, and clicking one applies
  it. The seek bar tiles are real seek bars; Wavy moves while a song plays.
- [ ] Sound tab: Playback engine and Equalizer. App tab: Close to the tray,
  Song notifications, Collapse Your Library, Motion, Performance, Pop-out
  player, Winamp player, Winamp skin, Spotify (Sign out), Keyboard shortcuts
  and Version.
- [ ] Narrow the window: the pictures fold into fewer columns, the controls go
  under their names, and nothing is cut off.

## 14. The right-click menu — **New in 0.7.0**

- [ ] Right-click a song in a playlist: the cover and name are at the top,
  with the length and the artists. Under them are four big buttons: **Play**,
  **Play next**, **Queue** and **Like**. Each works. Like turns to **Liked**
  and lit when the song is liked.
- [ ] Under the buttons: **Add to playlist** (opens Save in where the menu
  was), **Go to artist** or **Go to album**, and **Copy song link**. On an
  album's own page, Go to album isn't there. With several artists, each has
  its own Go to line.
- [ ] On one of your playlists: **Remove from this playlist** is there, and
  works.
- [ ] On a podcast episode: **Save** replaces Like, **Go to podcast** is there,
  and the last line is **Copy episode link**.
- [ ] The highlight glides from row to row under the pointer instead of each
  row lighting up by itself.
- [ ] Right-click a playlist, an album, an artist and a podcast, in Your
  Library, the sidebar and on Home. The menu shows the name and what it is,
  big buttons such as **Play**, **Shuffle**, **Play next** and **Queue**, then
  **Go to**, Follow or Save to Your Library (or Unfollow / Remove from Your
  Library), and Copy link. On a playlist of your own: **Edit details**.
- [ ] Right-click a public playlist of yours in the sidebar, without opening
  it first: **Edit details**, change only the name and save. It is still
  public and its description is still there.
- [ ] Right-click a row in the queue: **Remove** is a button in place of
  Queue, and it takes the song out.
- [ ] Right-click the song in the player bar and the song at the top of the
  queue or Now Playing: there is no Play button, and Play next and Queue
  work.
- [ ] Right-click near the right and bottom edges: the menu stays inside the
  window.
- [ ] Click anywhere else, or right-click again: it closes.
- [ ] It looks right in all four looks (glass, frosted, solid and flat).

## 15. Lyrics — **New in 0.7.0**

Open lyrics (Ctrl Shift L), on a song with synced lyrics, with the song
playing. Settings → Lyrics has the choices, and a few lines at the top that
show what each one does.

- [ ] A song whose lyrics only time each line: the whole line lights up as it
  starts and pulses into the next, with no light running across the words.
- [ ] A song whose lyrics time each word (if you find one): the line lights
  word by word as it is sung.
- [ ] Settings → Lyrics → **Movement**. Try each one: the lines at the top
  move that way at once, and so do the song's own lyrics.
  - **Pulse**: the lines glide up, and the next one swells and glows for a
    moment as it starts.
  - **Glide**: the lines glide up, those further away trailing a little.
  - **Fade**: nothing moves, the lines cross-fade to their new places.
  - **Bounce**: the lines hop up one after the other, a little too far, and
    settle.
  - **Stage**: one large line at a time, the next waiting below it. There is
    nothing to scroll.
- [ ] Size: **Small**, **Medium** and **Large** change the text, in the
  panel, in full screen and in the pop-out player's drawer.
- [ ] Alignment, **Left** or **Centre**: the lines line up as chosen. Lyrics
  that aren't synced follow it too.
- [ ] **Soft focus** on: lines away from the sung one are softly out of focus,
  not doubled or outlined. Off: they are sharp. Performance Low: no blur.
- [ ] **Look for them on**: Spotify, LRCLIB and Auto each find lyrics (not for
  every song), and the lyrics on screen change at once. Off: the panel says
  that lyrics are turned off.
- [ ] Click a line: the song seeks to it. Pause: the lyrics stop moving.
  Drag the seek bar a long way, playing and paused: they go to the right line.
- [ ] Motion Off: the lines move to their places at once.
- [ ] Restart the app: your choices are kept.

## 16. Winamp player letters — **New in 0.7.0**

Ctrl M, or Settings → App → Small players.

- [ ] With the built-in look (no skin): the song title and the playlist are
  in a small 8-bit pixel font. Accented letters, such as é and ü, show.
- [ ] Load a skin (`.wsz`) that has its own letters: the title and playlist
  use them. A skin without usable letters falls back to the pixel font.
- [ ] A long title scrolls along smoothly and wraps round. A short one stays
  still.
- [ ] Right-click the player: the menu is in pixel letters too, at the same
  size as the skin (Ctrl D changes it between 1×, 2× and 3×).
- [ ] The playlist's letters are in the skin's colours.
- [ ] Scroll a playlist and the queue down, then press Ctrl M twice: the full
  window comes back with rounded corners, and the page, the queue and the
  lyrics are where you left them.

## 17. Touch — **New in 0.6.0**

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

## 18. Other windows

- [ ] The pop-out player (Ctrl Shift P): controls and the waveform work, the
  queue and lyrics pull down, it stays on top when pinned, and it remembers
  where you put it.
- [ ] Drag songs between the pop-out player and the main window.
- [ ] The Winamp player (Ctrl M): load a skin (Settings → App → Winamp skin),
  change its size with Ctrl D, and try Z X C V B. Section 16 looks at its
  letters.

## 19. Windows integration

- [ ] Hover over Spotidwid in the taskbar: the preview shows Previous,
  Play/Pause and Next buttons, and they work.
- [ ] Media keys and headset buttons work with the app in the background.
- [ ] The Windows media overlay (volume flyout) shows the song and its controls.
- [ ] The tray icon: its menu works. With Settings → App → Close to the tray
  on, closing the window hides it in the tray.
- [ ] Song-change notifications, if they're turned on.

## 20. Devices, sleep timer, equalizer, engine

- [ ] The devices menu lists your Spotify devices. Switching plays there, and
  the visualisers stop because the audio isn't here.
- [ ] The sleep timer pauses at the end.
- [ ] The equalizer (Settings → Sound): presets and bands change the sound;
  Flat resets.
- [ ] Settings → Sound → Playback engine: switch to Spotify Soloist (needs the
  Soloist exe and key) and back to Built-in.

## 21. Account and friends

- [ ] Your avatar: the menu shows your account, profile, friend activity,
  settings and sign out (hold to confirm).
- [ ] The person button: friend activity lists what your friends play.

## 22. Shortcuts

- [ ] Press ? and try each shortcut on the list.

## 23. Speed and resources

Open Task Manager (Ctrl Shift Esc) → Details or Processes:

- [ ] Idle, paused, window open: CPU stays at about 0%.
- [ ] Minimised while playing: CPU near 0%. Nothing draws while it's hidden.
- [ ] Playing with a visualiser: note the CPU and GPU figures. They should be
  modest, and no higher than 0.4.0 at the same settings.
- [ ] Memory: about 40–80 MB in normal use.
- [ ] Animations stay smooth: panels sliding, full-screen rise, selectors gliding.
- [ ] **New in 0.7.0:** Playing with Liquid Glass and a visualiser, note the GPU
  figure too, and compare it with Clean. Glass copies and blurs part of the
  window every frame, so it costs more.

## 24. Things only a real account can check

- [ ] Liked Songs: saving and removing a song from anywhere shows up there right away.
- [ ] "Save in": adding and removing a song from several playlists at once.
- [ ] Browse pages: an artist with lots of releases, a long podcast, your top
  music and Your Episodes.
- [ ] Friend activity with friends who are listening right now.
- [ ] The waveform on songs that are cached from earlier listening.
