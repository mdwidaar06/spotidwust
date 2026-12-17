//! What the core tells the interface. The interface hands the core a
//! callback; the core calls it from whatever thread the news comes from
//! (librespot's event task, Soloist's log readers), so it must be cheap and
//! thread-safe: typically it pushes into a channel the UI drains.
use crate::engine::PlayerState;
use crate::queue::Snapshot;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub enum Event {
    /// Playing, paused, seeked, new song, volume, shuffle or repeat changed.
    PlayerState(PlayerState),
    /// The queue changed.
    Queue(Snapshot),
    /// Something couldn't be played.
    PlayerError(String),
    /// A line from Spotify Soloist's output (secrets already redacted).
    SoloistLog(String),
}

pub type Events = Arc<dyn Fn(Event) + Send + Sync>;

/// A callback that drops everything, for tests and tools.
pub fn ignore() -> Events {
    Arc::new(|_| {})
}
