//! An audio sink that runs every decoded packet through the equalizer and
//! hands it to the analyzer before the real output device plays it.
use crate::analysis::Analyzer;
use crate::eq::{EqState, Equalizer};
use librespot_playback::audio_backend::{Sink, SinkResult};
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
