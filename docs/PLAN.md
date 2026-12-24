# What's next

## Light and smooth

This comes before every new feature: Spotidwid is a light app. Each version is measured against the one before, and its
release notes say so when something went up, and why.

| | Limit |
|---|---|
| Processor while paused, minimised or in the tray | under 0.5 % of one core: nothing is drawn |
| Processor for one moving picture, on the app's side | under 1 ms |
| Memory | no more than the version before |
| Installer | 12 MB |
| The program itself | 35 MB |
| From the click to the window | half a second |

What keeps it that way:

- Nothing is drawn unless something changes. What moves with the music (`crates/app/src/live.rs`) moves without building
  the window again.
- Lists only build the rows that are in view, and covers are kept at the size they're shown.
- What's off costs nothing: MilkDrop, the Winamp player and the visualisers are made when they're opened, and gone when
  they're closed.
- Everything that moves can be slowed down or switched off: *Settings → Visualisers* for the pictures a second,
  *Settings → App* for Motion and Performance. The computer's own setting for less motion counts too.

`.github/workflows/native-measure.yml` measures two versions side by side on a Windows machine: start, memory, and
processor time while playing, paused and minimised.

## 0.8.0

Under way: [NOTES-0.8.md](NOTES-0.8.md) says what is done, what is left, and how to go on.

How it's worked on from here: light on usage. Small and simple jobs go to the lighter models, the strongest one is kept
for the hard parts, with few helpers and short lists.

## 0.7.9

- The big MilkDrop library (below), and MilkDrop as the app's background, off until switched on.
- Now playing shows the lyrics, the visualiser, or both.
- A logo to choose in *Settings → Look*, in the title bar, the taskbar and the tray: all those in `packaging/logos`, and
  the smile of before. *Groove light* is the usual one, a little wider and with simpler drawings for the small sizes.
- More visualiser styles: fireworks on the beat, a tunnel, particles, a record with bars round it. Each its own small
  program, measured against the ones there are.
- Maybe: lists kept on disk, so that Liked Songs and playlists are there at once.

## A big MilkDrop library

The well-known "Cream of the Crop" pack (projectM-visualizer/presets-cream-of-the-crop) has 9,795 presets: 112 MB as
files, 11 MB packed. Of these, 8,251 bring shader code of their own, which `core::milk` only notices and doesn't run. So
first that code has to be turned into what the graphics card takes here, then the pack can come along as one packed file.

## After 0.8.0: Mix

Playlists whose songs run into each other, as in Spotify's own Mix. The transitions saved in a playlist can't be read:
Spotify's Web API has no word of them, and its audio analysis is closed to new apps. So it would be a version of our own,
on the crossfade: a switch per playlist, off by default and free while it's off, with a few simple styles, and tempo and
key worked out from the songs as they play. Not with Spotify Soloist. Spotify's developer rules from 7 January 2027 don't
allow songs to overlap or be analysed: that has to be decided first.

## 0.9.0

- The Mac version comes back, and gets the same care as the Windows one.
- What you're listening to on Discord, and on Last.fm. Both off unless you switch them on.
- Start with Windows, in the tray.
- Your own keyboard shortcuts.

## Some day

- Signed installers, so that Windows and Macs stop warning about them. It needs a certificate; the ways to get one are in
  [RELEASING.md](RELEASING.md#code-signing).
