//! Spotidwid's core: everything except the interface. librespot playback
//! with an equalizer and an audio tap for the visualisers, the editable
//! queue, PKCE sign-in with refresh tokens in the OS keyring, user secrets,
//! Spotify Soloist, lyrics, friend activity and the Spotify Web API.
pub mod analysis;
pub mod auth;
pub mod color;
pub mod config;
pub mod engine;
pub mod eq;
pub mod events;
pub mod fullwave;
pub mod friends;
pub mod listen;
pub mod kept;
pub mod lyrics;
pub mod meters;
pub mod milk;
pub mod playout;
pub mod queue;
pub mod reorder;
pub mod secrets;
pub mod service;
pub mod sink;
pub mod soloist;
mod details;
pub mod home;
pub mod speakers;
pub mod update;
pub mod web;

pub use events::{Event, Events};
pub use service::{Core, Transport};
