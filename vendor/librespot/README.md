# librespot, with a few changes

These are the parts of [librespot](https://github.com/librespot-org/librespot) 0.8 that Spotidwid plays with, from the
fork the app Spotifast uses: [crmne/librespot](https://github.com/crmne/librespot), commit
`46053103d75932e3fa66250d794d4dd827e67c93` (MIT licence, see `LICENSE`). Next to 0.8.0 that fork brings, among others:

- **A song whose key Spotify refuses is told apart** (`PlayerEvent::AudioKeyUnavailable`), and the player stops there. 0.8.0
  goes on without the key, fails to decode the song, and does the same with the next.
- **Keys are asked for one at a time**, and more slowly after a refusal (`core/src/audio_key.rs`).
- **IPv6 and IPv4 addresses are raced** and connecting has a limit (`core/src/socket.rs`).
- **The next download server is tried** when one fails, and a load the player has moved on from stops.

## What we changed

- **Left out**: the parts we don't use (Connect, discovery, the program itself, and `oauth`, which `core` only needed for one
  error conversion), `.proto` files nothing reads, sound files for tests and the tests that need them.
- **The build doesn't ask git for a version** (`core/build.rs`), so nothing is built again for each commit, and ten or so
  crates less are needed.
