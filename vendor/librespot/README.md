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
- **Nothing waits for ever**: a server has 10 seconds to answer a sign-in (`core/src/connection/mod.rs`), and 15 to answer a
  request and 15 to send it all (`core/src/http_client.rs`). One request waits 10 seconds at most because a server asks for it.
- **An account without Premium doesn't end the program** (`check_catalogue` in `core/src/session.rs`). Spotidwid says so itself.
- **An account that gets no keys hears so sooner**: after four refusals in a row, each key is asked for only once more. And an
  answer may take 5 seconds, not 1.5 (`core/src/audio_key.rs`).
- **Requests over the dealer can be taken over** (`add_handle_for` in `core/src/dealer/manager.rs`): the second Jam somebody
  starts here is handled anew, where 0.8.0 only takes the first handler.
- **The log has no user name and no download addresses** (`core/src/session.rs`, `audio/src/fetch/mod.rs`).

## Tests

`cargo test` in this folder runs them; the app's own tests don't. It needs the internet once, for the crates of audio backends
we don't use.

## Moving to a newer version

Take `audio`, `core`, `metadata`, `playback` and `protocol` from the newer commit of the fork (or from librespot, once it has
these fixes), and make the changes above again: `git log vendor/librespot` has them as a commit of their own, and comments with
"Spotidwid" mark most. Without any of them needed, drop this folder and its lines under `[patch.crates-io]` in the root
`Cargo.toml`.
