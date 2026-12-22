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

- Everything works with Spotify Soloist too: visualisers, waveform, equalizer.
- Touch in every corner of the app.
- One song flows into the next: a crossfade that you set, and no gap at all without it.
- Songs equally loud, if you want that. Off unless you switch it on.
- Pause, jumping in a song and the volume react at once.

## 0.9.0

- The Mac version gets the same care as the Windows one.
- A slider to move the lyrics if they come too early or too late.
- What you're listening to on Discord, and on Last.fm. Both off unless you switch them on.
- Start with Windows, in the tray.
- Your own keyboard shortcuts.

## Some day

- Signed installers, so that Windows and Macs stop warning about them. It needs a certificate; the ways to get one are in
  [RELEASING.md](RELEASING.md#code-signing).
