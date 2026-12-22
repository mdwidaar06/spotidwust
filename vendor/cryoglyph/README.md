# cryoglyph, with one change

This is `cryoglyph` 0.1.0, which draws iced's text, as published on crates.io
(MIT, Apache 2.0 or Zlib licence, see the `LICENSE` files), with one change in
`src/shader.wgsl`: the edges of letters are weighted by the text's brightness
(`weight`), the way Windows does it. Without it, light text on a dark
background looks thin and blurry next to other apps.

To move to a newer version, take the new source from crates.io, add `weight`
and its call in `fs_main` again, or drop this folder and its line under
`[patch.crates-io]` in the root `Cargo.toml` if cryoglyph does this itself by
then.
