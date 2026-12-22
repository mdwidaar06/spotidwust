# Going on with 0.8.0

0.8.0 is paused until its next go-ahead: 0.7.2 came first. This page is for whoever picks it up; delete it when 0.8.0 is
released.

**Where it is.** Commit `5aff494`, "0.8.0 so far: ...", on `native-iced` has all of it. The commit after it takes it out again so
that 0.7.2 could be released from the code of 0.7.1. The commit "Back to 0.8.0" brings it back, together with the fixes of
0.7.2, if that has been made already. Otherwise: `git revert` the commit that took it out, and resolve `Cargo.toml`,
`Cargo.lock`, `packaging/packager.json` and `CHANGELOG.md` so that they keep 0.7.2.

## Done

- The player's own sound output (`crates/core/src/output/`), gapless, crossfade (off), volume levelling (off).
- Spotify Soloist's own line (`crates/core/src/soloist/link.rs`).
- Touch in the pop-out player, the Winamp player, Settings, the colour picker, the equalizer and MilkDrop's list.
- No click is lost on Windows when the pointer comes back to the same spot; `windows-measure.ps1` measures again.
- Soft pause: 150 ms on pause and resume, 60 ms on a skip or a seek (`ring.rs`: `SOFT`, `LEAVE`).
- In the core only: choosing the output device (`output::devices`, `Core::set_output`, `Settings::output`) and an
  equalizer for each device (`Equalizer::plays_on`, `Settings::equalizers`, `Event::PlaysOn`).

## Left

1. **Output picker in Settings, Sound** (`view/engine.rs`, `app/engine.rs`, `find.rs`): a list with "The computer's
   default" and what `output::devices()` returns. That call may take a moment: never while drawing, but when the tab or the
   list is opened. Say so when the chosen device isn't plugged in (the default one plays then). A made-up list in demo mode.
   Soloist always plays on the computer's default device: say that too.
2. **Equalizer**: name the device it is for, under its switch.
3. **Lyrics timing**: a slider in Settings, Lyrics, up to 3 s earlier or later, in tenths. The simplest way is to move the
   times in the lyrics when they arrive and when the slider moves (keep the ones that came), so a click on a line still
   goes to where it is sung. Then `lyrics_restyle`.
4. **Try the devices for real** on Linux with PulseAudio and two null sinks. On Linux the default device moving while music
   plays isn't noticed until the sound starts again. On Windows it is (`DeviceChanged`).
5. The changelog has the parts before the soft pause; add the rest. Then the checks and the release, as in
   [RELEASING.md](RELEASING.md), and a comparison with the version before.

## To decide

Spotify's developer policy from 7 January 2027 says not to "segue, mix, re-mix, or overlap" songs. That is what the
crossfade does. Keep it (off by default) or take it out: the owner decides. The same policy is why visualisers and the
equalizer don't listen to Spotify Soloist.
