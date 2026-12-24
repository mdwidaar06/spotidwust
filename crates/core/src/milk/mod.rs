//! MilkDrop presets: reading them, running their code and working out what to
//! draw. The app's `gfx::milk` does the drawing.
//!
//! `file` reads a `.milk` file into a `Preset`, `eel` is the language its code
//! is in, `show` runs one (or two, while one turns into the next) and gives
//! `Picture`s, made of what `draw` offers. `shader` turns the pixel shaders some
//! bring into ones the graphics card takes. `pack` keeps thousands in one file.
pub mod draw;
pub mod eel;
pub mod file;
pub mod pack;
pub mod shader;
pub mod show;

pub use file::Preset;
pub use pack::Pack;
pub use shader::Program;
pub use show::{Picture, Show, Sound};
