# Notes for 0.8.0

Working notes for whoever goes on with this branch. Delete this file before the release.

## Where this stands

This branch has the player's own audio output (`crates/core/src/output/`), written and tested: pause, seek and volume at
once, no gap between songs, crossfade, volume levelling (off by default), and it follows a changed sound device. It
started before 0.7.1's last commits: **merge `native-iced` first** and expect conflicts in `app/engine.rs`,
`view/engine.rs`, `view/settings/`, `core/{service,queue,color,eq}.rs` and `Cargo.lock`.

Tried on Linux with a silent sound card and in Wine. Not tried: a Mac build, a real Windows sound device, the
processor time of the sound thread in a release build, a real Spotify account.

What librespot and cpal do that is easy to trip over:

- On Windows a changed default device comes as `StreamInvalidated` or `DeviceNotAvailable`: open the stream again.
- On a Mac only the device's own format may be used: another rate would switch the device itself.
- A seek that fails while the same song is loaded again ends the whole process: `load()` stops the player first.
- A seek after the end of a song does nothing. A failed preload reports `Unavailable` with the current song's id.

## Still to do for 0.8.0

1. Bring this onto `native-iced`.
2. Everything works with Spotify Soloist too: visualisers, MilkDrop, waveform, equalizer where possible.
3. Touch in every corner: Settings' new tabs, visualiser tiles, the MilkDrop list, the small players.

The Mac comes in a later version: its build is commented out in `release.yml`, and the README's Mac link stays at 0.7.0.
`windows-measure.ps1` doesn't recognise the drawn window any more, so its start times read 120 s: mend it.

## To look into: a lost click on the maximise button

Seen once on GitHub's Windows machine (run 51032865043, first attempt, 150 %): the first click on the maximise button did
nothing for 10 seconds. The same code passed at 100, 125 and 150 % an hour before. The log shows that the press
(0x00a1) and the release (0x0202) reached `platform/frame.rs`, and that all "left the window" messages after them were
rightly swallowed. What the interface made of them isn't logged: add that to `windows-scaling.ps1`'s run first, and click
twenty times in a row there. The second failure of that run, a maximised window after the Winamp player, follows from it.

## Spotify Soloist

Read from Spotify's documentation on 2026-12-22, not tried with a real key.
Source: <https://developer.spotify.com/documentation/soloist/reference/websocket-api>

- Start it with `--ws 127.0.0.1:0`. It writes `ws.addr`, `ws.port` and `soloist.pid` into its data folder (`-D`) and
  removes them when it ends. No password and no encryption: keep it on this computer. Exit code 10: the build expired.
- WebSocket, JSON text: `{"type":"command","command":…}` with `play` (`uri`), `pause`, `skip_next`, `skip_prev`, `seek`
  (`position_ms`), `set_volume` (`volume` 0-100), `set_shuffle`, `set_repeat_context`, `set_repeat_track` (`enabled`),
  `add_to_queue` (`uri`), `activate`, `deactivate`, `get_auth_state`, `get_state`, `get_queue` (`limit`). The answer
  `command_result` only means that it was accepted.
- It sends `auth_state` first, then `playback_state` if signed in: status, item, context, position (`position_ms`,
  `timestamp_ms`, `speed`), volume, options. Later `track_changed`, `playback_changed`, `context_changed`,
  `options_changed`, `volume_changed`, `queue_changed`, `position_sync`.
- It can't start a list at a chosen song or change its queue: that stays with the Web API.
- It gives no sound data. For the visualisers, listen to what it plays: WASAPI process loopback on Windows, the
  monitor of a sink of its own on Linux, process taps on a Mac. An equalizer isn't possible that way on Windows: say so
  in Settings. Whether Spotify's terms allow listening in wasn't found: check that first.
- Spotify's developer terms change on 7 January 2027: read them before the release.
