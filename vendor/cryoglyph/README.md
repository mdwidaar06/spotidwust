# cryoglyph, with three changes

This is `cryoglyph` 0.1.0, which draws iced's text, as published on crates.io
(MIT, Apache 2.0 or Zlib licence, see the `LICENSE` files), with these changes:

- **The edges of letters are weighted by the text's brightness**, the way
  Windows does it (`weight` in `src/shader.wgsl`). Without it, light text on a
  dark background looks thin and blurry next to other apps.
- **It tells when glyphs had to make room for others** (`evictions` in
  `src/text_atlas.rs`). Our `iced_wgpu` keeps prepared text until then.
- **The texture for letters starts at 1024 × 1024**, not 256 × 256 (`new` there),
  so that seldom happens.

To move to a newer version, take the new source from crates.io and make the
same changes, or drop this folder and its line under `[patch.crates-io]` in the
root `Cargo.toml` if cryoglyph does this itself by then.
