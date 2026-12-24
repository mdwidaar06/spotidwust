//! An audio sink that runs every decoded packet through the equalizer and
//! hands it to the analyzer before the real output device plays it.
use crate::analysis::Analyzer;
use crate::eq::{EqState, Equalizer};
use librespot_playback::audio_backend::{Sink, SinkError, SinkResult};
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The speakers to play on, by name: `None` for the computer's default ones.
pub struct Wanted {
    name: Mutex<Option<String>>,
    /// Goes up with each choice, so the player notices without a lock.
    choices: AtomicU32,
}

impl Wanted {
    pub fn new(name: Option<String>) -> Self {
        Self { name: Mutex::new(name), choices: AtomicU32::new(0) }
    }
    pub fn set(&self, name: Option<String>) {
        *self.name.lock() = name;
        self.choices.fetch_add(1, Ordering::Release);
    }
}

/// Plays on the speakers wanted, and moves to others in the middle of a song.
pub struct Speaking<F> {
    open: F,
    inner: Option<Box<dyn Sink>>,
    wanted: Arc<Wanted>,
    choice: u32,
    playing: bool,
}

impl<F: Fn(Option<String>) -> Box<dyn Sink>> Speaking<F> {
    /// `open` opens the speakers of that name, which are there, or the default ones.
    pub fn new(open: F, wanted: Arc<Wanted>) -> Self {
        let mut new = Self { open, inner: None, choice: wanted.choices.load(Ordering::Acquire), wanted, playing: false };
        new.reopen();
        new
    }

    fn reopen(&mut self) {
        let name = self.wanted.name.lock().clone();
        // Opening some that aren't there would end the player.
        let name = name.filter(|name| {
            let there = crate::speakers::list().iter().any(|s| s.name == *name);
            if !there {
                log::warn!("the speakers chosen aren't there: playing on the default ones");
            }
            there
        });
        // The old ones are let go first: they may be the same.
        self.inner = None;
        self.inner = Some((self.open)(name));
    }

    /// Moves over if others were chosen.
    fn follow(&mut self) -> SinkResult<&mut Box<dyn Sink>> {
        let choice = self.wanted.choices.load(Ordering::Acquire);
        if choice != self.choice {
            self.choice = choice;
            self.reopen();
            if self.playing {
                self.inner.as_mut().ok_or(SinkError::NotConnected(String::new()))?.start()?;
            }
        }
        self.inner.as_mut().ok_or(SinkError::NotConnected("no speakers".into()))
    }
}

impl<F: Fn(Option<String>) -> Box<dyn Sink>> Sink for Speaking<F> {
    fn start(&mut self) -> SinkResult<()> {
        self.follow()?.start()?;
        self.playing = true;
        Ok(())
    }
    fn stop(&mut self) -> SinkResult<()> {
        self.playing = false;
        self.inner.as_mut().map_or(Ok(()), |s| s.stop())
    }
    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        self.follow()?.write(packet, converter)
    }
}

pub struct TapSink {
    inner: Box<dyn Sink>,
    analyzer: Arc<Analyzer>,
    eq: Arc<Equalizer>,
    eq_state: EqState,
    gain: Box<dyn Fn() -> f64 + Send>,
}

impl TapSink {
    /// `gain` is the volume librespot has already applied to the samples,
    /// so the waveform can measure the song rather than the volume knob.
    pub fn new(inner: Box<dyn Sink>, analyzer: Arc<Analyzer>, eq: Arc<Equalizer>, gain: Box<dyn Fn() -> f64 + Send>) -> Self {
        Self { inner, analyzer, eq, eq_state: EqState::default(), gain }
    }
}

impl Sink for TapSink {
    fn start(&mut self) -> SinkResult<()> {
        self.inner.start()
    }
    fn stop(&mut self) -> SinkResult<()> {
        // It plays out what it has first.
        let result = self.inner.stop();
        self.analyzer.ended();
        result
    }
    fn write(&mut self, mut packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        if let AudioPacket::Samples(samples) = &mut packet {
            self.eq_state.process(&self.eq, samples);
            self.analyzer.push(samples, (self.gain)());
        }
        let asked = Instant::now();
        let result = self.inner.write(packet, converter);
        // Its queue was full: that tells how far it has got.
        if asked.elapsed() > Duration::from_millis(5) {
            self.analyzer.waited();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Silent(Arc<Mutex<Vec<String>>>);
    impl Sink for Silent {
        fn start(&mut self) -> SinkResult<()> {
            self.0.lock().push("start".into());
            Ok(())
        }
        fn write(&mut self, _: AudioPacket, _: &mut Converter) -> SinkResult<()> {
            self.0.lock().push("write".into());
            Ok(())
        }
    }

    #[test]
    fn it_moves_to_other_speakers_while_it_plays() {
        let log = Arc::<Mutex<Vec<String>>>::default();
        let wanted = Arc::new(Wanted::new(None));
        let of = log.clone();
        let mut sink = Speaking::new(
            move |name: Option<String>| {
                of.lock().push(format!("open {name:?}"));
                Box::new(Silent(of.clone())) as Box<dyn Sink>
            },
            wanted.clone(),
        );
        let mut converter = Converter::new(None);
        let mut write = |sink: &mut dyn Sink| sink.write(AudioPacket::Samples(vec![0.0; 2]), &mut converter).unwrap();
        sink.start().unwrap();
        write(&mut sink);
        // Ones that aren't there: the default ones do.
        wanted.set(Some("nowhere".into()));
        write(&mut sink);
        write(&mut sink);
        assert_eq!(*log.lock(), ["open None", "start", "write", "open None", "start", "write", "write"]);
        sink.stop().unwrap();
        wanted.set(None);
        assert_eq!(log.lock().len(), 7, "nothing is opened while it rests");
    }
}
