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
pub mod folders;
pub mod friends;
pub mod jam;
pub mod listen;
pub mod kept;
pub mod lyrics;
pub mod meters;
pub mod milk;
pub mod output;
pub mod queue;
pub mod reorder;
pub mod secrets;
pub mod service;
mod similar;
pub mod soloist;
mod details;
pub mod home;
pub mod speakers;
pub mod update;
mod vault;
pub mod words;
pub mod web;

pub use events::{Event, Events};
pub use service::{Core, Transport};
