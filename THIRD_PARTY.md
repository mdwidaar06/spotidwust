# Credits

- **Spotifast** (MIT) by Carmine Paolino (crmne) — the idea and the feature list Spotidwid follows: an editable queue, librespot playback, Winamp skins. No Spotifast code is copied.
- **librespot** (MIT) — Spotify Connect and audio streaming in Rust. `vendor/librespot` holds the parts Spotidwid plays with, from the fork Spotifast uses (crmne/librespot, MIT), with small changes described there.
- **iced** (MIT) by Héctor Ramón and contributors — the interface. `vendor/iced_wgpu` is its renderer and `vendor/cryoglyph` (MIT, Apache 2.0 or Zlib) its text drawing, each with small changes described there.
- **rustfft**, **keyring**, **souvlaki**, **tray-icon** and the other libraries in `Cargo.lock` come under their own licences.
- **LRCLIB** — free synced lyrics, used when Spotify has none.
- Winamp `.wsz` skins belong to their authors. Spotidwid ships none; its built-in mini player look is original.

Spotidwid is a personal project. It is not made by, endorsed by or affiliated with Spotify AB or Apple Inc. "Spotify" and "Apple Music" are their owners' trademarks.

## Lucide icons
Interface icons come from [Lucide](https://lucide.dev) (`lucide` on npm; the native app embeds SVGs from `lucide-static` in `crates/app/assets/icons`), ISC licence.
Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of Feather (MIT). All other copyright (c) for Lucide are held by Lucide Contributors 2022.

## Fonts
The fonts in `crates/app/assets/fonts` are under the SIL Open Font License 1.1, a copy of which is beside them. They are cut down from the originals (see the README there).
- Google Sans: Copyright 2025 The Google Sans Project Authors (https://github.com/googlefonts/googlesans)
- Google Sans Rounded, a cut of Google Sans Flex: Copyright 2015 The Google Sans Flex Authors (https://github.com/googlefonts/googlesans-flex)
- Pixelify Sans: Copyright 2021 The Pixelify Sans Project Authors (https://github.com/eifetx/Pixelify-Sans)
