# iced_wgpu, with a few changes

This is `iced_wgpu` 0.14.0, iced's own renderer, as published on crates.io
(MIT licence, see `LICENSE`), with these changes:

- **The frame can be copied** (`src/window/compositor.rs`, search for
  `COPY_SRC`): the window's texture is created so that it can also be copied
  from, where the system supports that. Spotidwid's glass needs it. A floating
  surface copies what has been drawn under it, then bends and blurs the copy
  (`crates/app/src/gfx/glass.rs`).
- **Sharp icons.** An SVG is drawn at exactly the number of pixels it takes up
  on the screen, and placed on whole pixels (`on_pixels` in `src/image/mod.rs`,
  `upload` in `src/image/vector.rs`); it used to be drawn a pixel larger and
  squeezed in at 125 % and 150 % scaling. Small one-colour icons also get their
  straight lines moved onto whole pixels, like hinted letters
  (`src/image/fit.rs`).
- **Clean edges on SVGs that keep their own colours**: they were multiplied by
  their transparency twice, which left a dark rim (`upload` again).
- **The system's fonts are only read for SVGs with text in them** (`load`), which
  saves time and memory at the start.
- **A clipped picture's last row and column keep their strength** when it is
  snapped to whole pixels (`src/shader/image.wgsl`).
- **What hasn't changed isn't prepared and uploaded again.** With music playing,
  nearly every frame shows the same text, boxes and pictures as the one before.
  Text: `Shown` in `src/text.rs` and `is_disturbed` in `src/lib.rs`. The rest:
  `held` in `src/buffer.rs`.
- **Room for 32 boxes per layer at first, not 2,000** (`INITIAL_INSTANCES` in
  `src/quad.rs`): it grows when it has to. That was most of a megabyte of
  graphics memory for each layer.

To move to a newer iced, take the new `iced_wgpu` from crates.io and make the
same changes. Drop this folder and its line under `[patch.crates-io]` in the
root `Cargo.toml` if iced ever offers all of this itself.
