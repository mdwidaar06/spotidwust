//! Display rendering results on windows.
pub mod compositor;
#[cfg(windows)]
mod see_through;

pub use compositor::Compositor;
pub use wgpu::Surface;
