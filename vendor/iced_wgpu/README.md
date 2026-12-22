# iced_wgpu, with one change

This is `iced_wgpu` 0.14.0, iced's own renderer, as published on crates.io
(MIT licence, see `LICENSE`), with one change in
`src/window/compositor.rs`: the window's texture is created so that it can
also be copied from, where the system supports that.

Spotidwid's glass needs it. A floating surface copies what has been drawn
under it, then bends and blurs the copy (`crates/app/src/gfx/glass.rs`).

To move to a newer iced, take the new `iced_wgpu` from crates.io, make the
same change (search for `COPY_SRC` in `configure_surface`), and drop this
folder and the `[patch.crates-io]` lines in the root `Cargo.toml` if iced
ever offers it itself.
