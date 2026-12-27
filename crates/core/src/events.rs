//! What the core tells the interface. The interface hands the core a
//! callback; the core calls it from whatever thread the news comes from
//! (librespot's event task, Soloist's task), so it must be cheap and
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
    /// The Jam joined, or that it was left.
    Jam(Option<crate::jam::About>),
    /// The Jam ended by itself, and why.
    JamOver(&'static str),
    /// The built-in player plays on this device now, with that one's equalizer.
    PlaysOn(crate::speakers::Speakers),
    /// Something couldn't be played.
    PlayerError(String),
    /// Spotify refuses the key of the song that should play, as it does for
    /// some accounts. Playback stopped at that song; playing tries it again.
    KeyRefused,
    /// A song's whole waveform, measured from its file: peaks 0..1 per 100 ms.
    Waveform { track: String, peaks: Vec<f32> },
    /// How good what Spotify Soloist plays is, or that it isn't known.
    SoloistQuality(Option<crate::soloist::Quality>),
    /// What Spotify Soloist plays, as it says itself, in which run of it.
    SoloistPlays(u64, crate::soloist::Heard),
    /// What comes next there.
    SoloistQueue(u64, Snapshot),
    /// How far Spotify Soloist has got, and in which run of it (`soloist::Start::run`).
    Soloist(u64, crate::soloist::Status),
}

pub type Events = Arc<dyn Fn(Event) + Send + Sync>;

/// A callback that drops everything, for tests and tools.
pub fn ignore() -> Events {
    Arc::new(|_| {})
}
