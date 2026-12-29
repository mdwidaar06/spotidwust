//! Measures a whole song's waveform from the file librespot cached.
//!
//! The progressive waveform only covers the parts you've heard, and it's
//! measured after the volume knob. librespot saves each file to its audio
//! cache once the download finishes (seconds after a song starts), so this
//! waits for that file, decrypts and decodes it off the async runtime, and
//! keeps its loudness (RMS) per 100 ms. Nothing is downloaded twice.
use crate::analysis::BUCKET_FRAMES;
use crate::listen::SAMPLE_RATE;
use anyhow::{anyhow, Context, Result};
use librespot_audio::AudioDecrypt;
use librespot_core::audio_key::AudioKey;
use librespot_core::{FileId, Session, SpotifyId, SpotifyUri};
use librespot_metadata::audio::{AudioFileFormat, AudioFiles, AudioItem};
use librespot_playback::decoder::{AudioDecoder, AudioPacket, SymphoniaDecoder};
use std::io::{Cursor, Read};
use std::time::Duration;
use symphonia::core::probe::Hint;

/// Where Spotify's Ogg header ends and the Vorbis stream starts.
const OGG_HEADER_END: usize = 0xa7;
/// How long to wait for the download to land in the cache.
const WAIT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_secs(2);

/// The formats librespot tries, in its order, for a bitrate setting.
fn formats(kbps: u16) -> [AudioFileFormat; 7] {
    use AudioFileFormat::*;
    match kbps {
        96 => [OGG_VORBIS_96, MP3_96, OGG_VORBIS_160, MP3_160, MP3_256, OGG_VORBIS_320, MP3_320],
        160 => [OGG_VORBIS_160, MP3_160, OGG_VORBIS_96, MP3_96, MP3_256, OGG_VORBIS_320, MP3_320],
        _ => [OGG_VORBIS_320, MP3_320, MP3_256, OGG_VORBIS_160, MP3_160, OGG_VORBIS_96, MP3_96],
    }
}

/// The file librespot plays of those a song comes in.
fn chosen(files: &AudioFiles, kbps: u16) -> Option<(AudioFileFormat, FileId)> {
    formats(kbps).into_iter().find_map(|format| files.get(&format).map(|id| (format, *id)))
}

/// What a song that comes in these files is played as: its kind, and its kbps.
pub fn played_as(files: &AudioFiles, kbps: u16) -> Option<(&'static str, u16)> {
    use AudioFileFormat::*;
    let (format, _) = chosen(files, kbps)?;
    let kbps = match format {
        OGG_VORBIS_96 | MP3_96 => 96,
        OGG_VORBIS_160 | MP3_160 => 160,
        MP3_256 => 256,
        _ => 320,
    };
    Some((if AudioFiles::is_ogg_vorbis(format) { "Ogg Vorbis" } else { "MP3" }, kbps))
}

/// Which of these files that is.
pub fn file_of(files: &AudioFiles, kbps: u16) -> Option<FileId> {
    chosen(files, kbps).map(|(_, id)| id)
}

/// The song's loudness, 0..1 per 100 ms, once its file is in the cache.
pub async fn measure(session: Session, uri: &str, kbps: u16) -> Result<Vec<f32>> {
    let uri = SpotifyUri::from_uri(uri).map_err(|e| anyhow!("{uri}: {e}"))?;
    let id: SpotifyId = (&uri).try_into().map_err(|_| anyhow!("no track id"))?;
    let item = AudioItem::get_file(&session, uri).await.map_err(|e| anyhow!("{e}"))?;
    let duration_ms = item.duration_ms;
    let (format, file_id) = chosen(&item.files, kbps).context("no playable file")?;
    let cache = session.cache().cloned().context("no audio cache")?;

    // librespot writes the file in place once it's complete, so wait until
    // it's there and its size has settled.
    let started = tokio::time::Instant::now();
    let mut last_len = None;
    let file = loop {
        if started.elapsed() > WAIT {
            return Err(anyhow!("the file never reached the cache"));
        }
        let len = cache.file(file_id).and_then(|f| f.metadata().ok()).map(|m| m.len());
        if len.is_some() && len == last_len {
            break cache.file(file_id).context("the cached file went away")?;
        }
        last_len = len;
        tokio::time::sleep(POLL).await;
    };
    // Not while Spotify refuses keys: the songs to play come first.
    let key = session.audio_key().try_request(id, file_id).await.ok();
    tokio::task::spawn_blocking(move || peaks(file, key, format, duration_ms)).await?
}

fn peaks(file: std::fs::File, key: Option<AudioKey>, format: AudioFileFormat, duration_ms: u32) -> Result<Vec<f32>> {
    let mut bytes = Vec::new();
    AudioDecrypt::new(key, file).read_to_end(&mut bytes)?;
    decode(bytes, format, duration_ms)
}

/// Loudness per 100 ms of a decrypted file, as librespot caches it.
fn decode(mut bytes: Vec<u8>, format: AudioFileFormat, duration_ms: u32) -> Result<Vec<f32>> {
    if AudioFiles::is_ogg_vorbis(format) {
        bytes.drain(..OGG_HEADER_END.min(bytes.len()));
    }
    let mut hint = Hint::new();
    if let Some(mime) = AudioFiles::mime_type(format) {
        hint.mime_type(mime);
    }
    let mut decoder = SymphoniaDecoder::new(Cursor::new(bytes), hint).map_err(|e| anyhow!("{e}"))?;
    let mut wave = Wave::default();
    loop {
        match decoder.next_packet() {
            Ok(Some((_, AudioPacket::Samples(samples)))) => wave.push(&samples),
            Ok(Some(_)) => {}
            Ok(None) => break,
            // A damaged packet near the end is fine; one early on isn't.
            Err(e) if wave.covers(duration_ms) => {
                log::debug!("waveform decode stopped near the end: {e}");
                break;
            }
            Err(e) => return Err(anyhow!("{e}")),
        }
    }
    Ok(wave.finish())
}

/// Loudness (RMS) per 100 ms from interleaved stereo samples, the same way
/// the live analyser measures it.
#[derive(Default)]
struct Wave {
    values: Vec<f32>,
    sq: f64,
    frames: usize,
}

impl Wave {
    fn push(&mut self, samples: &[f64]) {
        for &[left, right] in samples.as_chunks::<2>().0 {
            let mono = ((left + right) * 0.5) as f32;
            self.sq += f64::from(mono * mono);
            self.frames += 1;
            if self.frames.is_multiple_of(BUCKET_FRAMES) {
                self.close(BUCKET_FRAMES);
            }
        }
    }

    fn covers(&self, duration_ms: u32) -> bool {
        self.frames * 1000 / SAMPLE_RATE >= duration_ms as usize * 95 / 100
    }

    fn close(&mut self, frames: usize) {
        self.values.push(((self.sq / frames as f64).sqrt() as f32).min(1.0));
        self.sq = 0.0;
    }

    fn finish(mut self) -> Vec<f32> {
        let rest = self.frames % BUCKET_FRAMES;
        if rest > 0 {
            self.close(rest);
        }
        self.values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loudness_per_tenth_of_a_second() {
        let mut wave = Wave::default();
        // 0.25 s of stereo: loud, then quiet, then a short loud tail.
        let mut samples = Vec::new();
        for i in 0..(SAMPLE_RATE / 4) {
            let v = if i < BUCKET_FRAMES { 0.8 } else if i < 2 * BUCKET_FRAMES { 0.1 } else { -0.5 };
            samples.extend([v, v]);
        }
        wave.push(&samples);
        assert!(wave.covers(240));
        assert!(!wave.covers(1000));
        let peaks = wave.finish();
        assert_eq!(peaks.len(), 3);
        assert!((peaks[0] - 0.8).abs() < 1e-6);
        assert!((peaks[1] - 0.1).abs() < 1e-6);
        assert!((peaks[2] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn decodes_a_cached_ogg_file() {
        // Two seconds of a 440 Hz tone, loud then quiet, behind the header
        // Spotify puts in front of its Ogg files.
        let mut bytes = vec![0u8; OGG_HEADER_END];
        bytes.extend_from_slice(include_bytes!("../testdata/tone.ogg"));
        let wave = decode(bytes, AudioFileFormat::OGG_VORBIS_160, 2000).unwrap();
        assert!((20..=21).contains(&wave.len()), "{} values", wave.len());
        // ffmpeg's tone has an amplitude of 1/8, turned to 0.9 and then 0.1;
        // a sine's RMS is its amplitude over the square root of two.
        let rms = |amplitude: f32| amplitude / 8.0 / 2f32.sqrt();
        let loud = wave[2..8].iter().sum::<f32>() / 6.0;
        let quiet = wave[12..18].iter().sum::<f32>() / 6.0;
        assert!((loud - rms(0.9)).abs() < rms(0.9) * 0.05, "loud {loud}");
        assert!((quiet - rms(0.1)).abs() < rms(0.1) * 0.1, "quiet {quiet}");
    }

    #[test]
    fn the_file_that_plays_is_named() {
        use AudioFileFormat::*;
        let files = |all: &[AudioFileFormat]| {
            let mut files = AudioFiles::default();
            for format in all {
                files.insert(*format, FileId([0; 20]));
            }
            files
        };
        assert_eq!(played_as(&files(&[OGG_VORBIS_96, OGG_VORBIS_160, OGG_VORBIS_320]), 320), Some(("Ogg Vorbis", 320)));
        // Not there in the quality asked for.
        assert_eq!(played_as(&files(&[OGG_VORBIS_96, OGG_VORBIS_160]), 320), Some(("Ogg Vorbis", 160)));
        assert_eq!(played_as(&files(&[MP3_96]), 320), Some(("MP3", 96)));
        assert_eq!(played_as(&files(&[FLAC_FLAC]), 320), None);
    }

    #[test]
    fn librespots_format_order() {
        assert_eq!(formats(320)[0], AudioFileFormat::OGG_VORBIS_320);
        assert_eq!(formats(160)[0], AudioFileFormat::OGG_VORBIS_160);
        assert_eq!(formats(96)[0], AudioFileFormat::OGG_VORBIS_96);
    }
}
