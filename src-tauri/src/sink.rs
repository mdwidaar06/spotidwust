//! An audio sink that hands every decoded packet to the analyzer before the
//! real output device plays it.
use crate::analysis::Analyzer;
use librespot_playback::audio_backend::{Sink, SinkResult};
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use std::sync::Arc;

pub struct TapSink {
    inner: Box<dyn Sink>,
    analyzer: Arc<Analyzer>,
}

impl TapSink {
    pub fn new(inner: Box<dyn Sink>, analyzer: Arc<Analyzer>) -> Self {
        Self { inner, analyzer }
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
    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        if let AudioPacket::Samples(samples) = &packet {
            self.analyzer.push(samples);
        }
        self.inner.write(packet, converter)
    }
}
