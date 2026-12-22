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
    /// The song ended and playback paused there, as `pause_after_song` asked.
    PausedAfterSong,
    /// The built-in player plays on this device now, with that one's equalizer.
    PlaysOn(crate::output::Device),
    /// Something couldn't be played.
    PlayerError(String),
    /// A song's whole waveform, measured from its file: peaks 0..1 per 100 ms.
    Waveform { track: String, peaks: Vec<f32> },
    /// What Spotify Soloist plays, or that the line to it closed.
    Soloist(Option<crate::soloist::Heard>),
    /// A line from Spotify Soloist's output (secrets already redacted).
    SoloistLog(String),
}

pub type Events = Arc<dyn Fn(Event) + Send + Sync>;

/// A callback that drops everything, for tests and tools.
pub fn ignore() -> Events {
    Arc::new(|_| {})
}
