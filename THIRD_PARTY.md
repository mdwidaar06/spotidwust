# Credits

- **Spotifast** (MIT) by Carmine Paolino (crmne) — the idea and the feature list Spotidwid follows: an editable queue, librespot playback, Winamp skins. How Spotidwid sets up, runs, controls and hears Spotify Soloist (`crates/core/src/soloist`) and finds an artist's popular songs (`crates/core/src/details.rs`) is adapted from it, and so is how the player bar's spectrum moves (`COLUMNS` in `crates/core/src/listen.rs` and `meters.rs`); its licence is below.
- **librespot** (MIT) — Spotify Connect and audio streaming in Rust. `vendor/librespot` holds the parts Spotidwid plays with, from the fork Spotifast uses (crmne/librespot, MIT), with small changes described there.
- **iced** (MIT) by Héctor Ramón and contributors — the interface. `vendor/iced_wgpu` is its renderer and `vendor/cryoglyph` (MIT, Apache 2.0 or Zlib) its text drawing, each with small changes described there.
- **rustfft**, **keyring**, **souvlaki**, **tray-icon** and the other libraries in `Cargo.lock` come under their own licences.
- **LRCLIB** — free synced lyrics, used when Spotify has none.
- **Cream of the Crop** — the MilkDrop presets in `crates/app/assets/milk/library.pack`, from the projectM team's collection ([presets-cream-of-the-crop](https://github.com/projectM-visualizer/presets-cream-of-the-crop)), chosen and sorted by ISOSCELES. The presets belong to their authors, whose names are in the presets' names. Almost none came with a licence; they were released freely and have been part of many programs for two decades, so the collection treats them as public domain. If you made one and don't want it here, please say so: it will be taken out.
  Its *Ocean* list also has presets by Martin and En D from [presets-milkdrop-original](https://github.com/projectM-visualizer/presets-milkdrop-original), [presets-en-d](https://github.com/projectM-visualizer/presets-en-d) and [butterchurn-presets](https://github.com/jberg/butterchurn-presets) (MIT). The same goes for them.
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

## Spotifast
MIT License

Copyright (c) 2026 Carmine Paolino

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
