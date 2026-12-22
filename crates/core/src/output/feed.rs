//! The player's end: takes the sound as it is decoded.
use super::ring::Frame;
use super::{Place, Shared};
use crate::listen::SAMPLE_RATE;
use librespot_core::SpotifyUri;
use librespot_playback::audio_backend::{Sink, SinkResult};
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use librespot_playback::player::{PlayerEvent, PlayerEventChannel};
use parking_lot::Mutex;
use std::sync::Arc;

/// Follows what the player says to know which of the things asked of it it's at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Follow {
    pub place: Place,
    /// The player's own number for the song.
    request: Option<u64>,
}

impl Follow {
    /// `loads`: how many songs were loaded before this player was made.
    pub fn new(loads: u64) -> Self {
        Self { place: Place { load: loads, seek: 0 }, request: None }
    }

    pub fn hear(&mut self, event: &PlayerEvent) {
        match event {
            // A song sought while it's still loading is loaded again, with the same number.
            PlayerEvent::PlayRequestIdChanged { play_request_id } if self.request == Some(*play_request_id) => self.place.seek += 1,
            PlayerEvent::PlayRequestIdChanged { play_request_id } => {
                self.request = Some(*play_request_id);
                self.place = Place { load: self.place.load + 1, seek: 0 };
            }
            PlayerEvent::Seeked { .. } => self.place.seek += 1,
            _ => {}
        }
    }
}

/// Hears every bit of a song's sound, as it was made: which song, and from
/// which of its frames on.
pub type Measure = Box<dyn FnMut(&SpotifyUri, u64, &[Frame]) + Send>;

pub struct Feed {
    shared: Arc<Shared>,
    /// What the player says, from when it's made on.
    events: Arc<Mutex<Option<PlayerEventChannel>>>,
    follow: Follow,
    song: Option<SpotifyUri>,
    /// The song's frame that comes next.
    at: u64,
    /// Packets that came while the player hadn't done yet what it was asked to.
    late: u32,
    measure: Measure,
}

/// The player does what it's asked before the next packet or the one after.
/// If it still hasn't by this many, it couldn't, and goes on where it was.
const REFUSED: u32 = 12;

impl Feed {
    pub fn new(output: &super::Output, events: Arc<Mutex<Option<PlayerEventChannel>>>, loads: u64, measure: Measure) -> Self {
        Self { shared: output.0.clone(), events, follow: Follow::new(loads), song: None, at: 0, late: 0, measure }
    }

    /// Everything the player said since the last packet is about this one.
    fn listen(&mut self) {
        let mut events = self.events.lock();
        while let Some(event) = events.as_mut().and_then(|e| e.try_recv().ok()) {
            self.follow.hear(&event);
            if let PlayerEvent::Playing { track_id, position_ms, .. } | PlayerEvent::Seeked { track_id, position_ms, .. } = event {
                self.at = u64::from(position_ms) * SAMPLE_RATE as u64 / 1000;
                self.song = Some(track_id);
            }
        }
    }

    fn take(&mut self, frames: Vec<Frame>) {
        self.listen();
        let at = self.at;
        self.at += frames.len() as u64;
        {
            let desk = self.shared.desk.lock();
            if self.follow.place < desk.gate {
                self.late += 1;
                if self.late < REFUSED || self.follow.place.load < desk.gate.load {
                    return;
                }
                self.follow.place = desk.gate;
            }
        }
        self.late = 0;
        if let Some(song) = &self.song {
            (self.measure)(song, at, &frames);
        }
        let mut desk = self.shared.desk.lock();
        let place = self.follow.place;
        let useless = |desk: &super::Desk| desk.closed || place < desk.gate;
        if desk.mixer.depth_of(place) >= desk.least() + super::BURST {
            while !useless(&desk) && desk.mixer.depth_of(place) >= desk.least() {
                self.shared.room.wait(&mut desk);
            }
        }
        if useless(&desk) {
            return;
        }
        let blend = if desk.blends { desk.blend } else { 0 };
        desk.mixer.feed(place, at, blend, frames);
        if desk.hungry {
            self.shared.work.notify_all();
        }
    }
}

impl Sink for Feed {
    fn start(&mut self) -> SinkResult<()> {
        Ok(())
    }

    fn stop(&mut self) -> SinkResult<()> {
        Ok(())
    }

    fn write(&mut self, packet: AudioPacket, _: &mut Converter) -> SinkResult<()> {
        if let AudioPacket::Samples(samples) = packet {
            self.take(samples.as_chunks::<2>().0.iter().map(|[l, r]| [*l as f32, *r as f32]).collect());
        }
        Ok(())
    }
}
