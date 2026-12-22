# Building Spotidwid

You need [Git](https://git-scm.com) and [Rust](https://rustup.rs). No Node.js, no webview.

- **Windows:** also the Visual Studio Build Tools with *Desktop development with C++*. In PowerShell:

  ```powershell
  winget install --id Git.Git -e
  winget install --id Rustlang.Rustup -e
  winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  ```

- **Linux:** `libasound2-dev libdbus-1-dev libgtk-3-dev libxdo-dev pkg-config libxkbcommon-dev libwayland-dev`

Then:

```sh
git clone -b native-iced https://github.com/mdwidaar06/spotidwust.git
cd spotidwust
cargo run --release -p spotidwid
```

The first build takes 5 to 10 minutes, later ones less than a minute. The program is `target/release/spotidwid`.

## Without an account

`SPOTIDWID_DEMO=1` starts it with made-up songs and a made-up tune, without signing in. `SPOTIDWID_HOME=<folder>` keeps
its settings somewhere else, and `ICED_BACKEND=tiny-skia` draws without the graphics card.

## Before a change goes in

```sh
cargo clippy --workspace --all-targets
cargo test --workspace
```

Both have to be clean. [PLAN.md](PLAN.md#light-and-smooth) has the limits for processor time, memory and size, and
[TESTING.md](TESTING.md) a list of things to try by hand.

## Where things are

```
crates/core     the player without its interface: sign-in, playback, the queue, the equalizer, what the music
                sounds like at each moment, Spotify's Web API, lyrics, settings, secrets, updates
crates/app      the interface: pages, player bar, menus, looks and themes, visualisers, the small players
vendor          two libraries of iced's with small changes; the README in each says which and why
packaging       the installers, the logo
docs            how it works (HOW-IT-WORKS.md), releases (RELEASING.md), what's next (PLAN.md), pictures
```

[HOW-IT-WORKS.md](HOW-IT-WORKS.md) explains how it works inside. [RELEASING.md](RELEASING.md) has the installers, signing and how a
version is published.
