//! An audio sink that runs every decoded packet through the equalizer and
//! hands it to the analyzer before the real output device plays it.
use crate::analysis::Analyzer;
use crate::eq::{EqState, Equalizer};
use librespot_playback::audio_backend::{Sink, SinkResult};
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use std::sync::Arc;

pub struct TapSink {
    inner: Box<dyn Sink>,
    analyzer: Arc<Analyzer>,
    eq: Arc<Equalizer>,
    eq_state: EqState,
}

impl TapSink {
    pub fn new(inner: Box<dyn Sink>, analyzer: Arc<Analyzer>, eq: Arc<Equalizer>) -> Self {
        Self { inner, analyzer, eq, eq_state: EqState::default() }
    }
}

impl Sink for TapSink {
    fn start(&mut self) -> SinkResult<()> {
        self.inner.start()
    }
    fn stop(&mut self) -> SinkResult<()> {
        self.analyzer.silence();
        self.inner.stop()
    }
    fn write(&mut self, mut packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        if let AudioPacket::Samples(samples) = &mut packet {
            self.eq_state.process(&self.eq, samples);
            self.analyzer.push(samples);
        }
        self.inner.write(packet, converter)
    }
}
