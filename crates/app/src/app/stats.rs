//! Stats for nerds: what the song playing really is, on its way to the
//! speakers. Only what the players say of themselves: nothing is guessed.
use super::engine::Engine;
use super::panel::Pnl;
use super::{App, Message};
use crate::prefs::{NowShows, Panel};
use iced::{time, Subscription};
use spotidwid_core::engine::Stream;
use spotidwid_core::soloist::Quality;
use std::time::Duration;

/// How often it's looked again while the numbers are on screen.
const EVERY: Duration = Duration::from_secs(3);

/// One line: what it is, what it says, and whether it's less than was asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub what: &'static str,
    pub says: String,
    pub less: bool,
}

fn fact(what: &'static str, says: impl Into<String>) -> Fact {
    Fact { what, says: says.into(), less: false }
}

/// A quality by its number in Settings, with about how many kbps Spotify gives for it.
fn level(level: u8, bits: Option<u8>) -> String {
    match level {
        1 => "Low, about 24 kbps".into(),
        2 => "Normal, about 96 kbps".into(),
        3 => "High, about 160 kbps".into(),
        4 => "Very high, about 320 kbps".into(),
        _ => bits.map_or("Lossless".into(), |bits| format!("Lossless, {bits}-bit")),
    }
}

/// "44.1 kHz".
fn khz(rate: u32) -> String {
    format!("{} kHz", f64::from(rate) / 1000.0)
}

/// What was asked of Soloist, and what it says it plays.
fn soloist(asked: u8, gets: Option<Quality>) -> Vec<Fact> {
    let got = match gets {
        Some(quality) => level(quality.level(), if let Quality::Lossless(bits) = quality { bits } else { None }),
        None => "Soloist doesn't say yet".into(),
    };
    vec![fact("You chose", level(asked, None)), Fact { less: gets.is_some_and(|q| q.level() < asked), ..fact("You get", got) }]
}

/// What the built-in player plays.
fn built_in(asked: u16, codec: &str, kbps: u16, stream: &Stream) -> Vec<Fact> {
    let mut facts = vec![fact("You chose", format!("{asked} kbps"))];
    if kbps > 0 {
        facts.push(Fact { less: kbps < asked, ..fact("You get", format!("{codec}, {kbps} kbps")) });
    }
    let measured = match (stream.kbps(), stream.bytes) {
        (Some(kbps), Some(bytes)) => format!("{kbps} kbps on average, {:.1} MB", bytes as f64 / 1e6),
        _ => "Once the whole song is here".into(),
    };
    facts.push(fact("Measured", measured));
    facts.push(fact("Song", "44.1 kHz, stereo"));
    if let Some(taken) = &stream.taken {
        let sample = match taken.sample.as_str() {
            "f32" => "32-bit float",
            "i16" => "16-bit",
            "i32" => "32-bit",
            other => other,
        };
        let channels = if taken.channels == 2 { "stereo".into() } else { format!("{} channels", taken.channels) };
        facts.push(fact("To the speakers", format!("{}, {channels}, {sample}", khz(taken.rate))));
    }
    facts
}

impl App {
    /// They show under the cover of the Now Playing panel.
    pub fn stats_on_screen(&self) -> bool {
        self.prefs.stats && self.prefs.panel == Some(Panel::NowPlaying) && !self.prefs.now_shows.lyrics() && !self.panel.full && self.player.item.is_some()
    }

    /// What there is to say. Empty while another device plays.
    pub fn stats(&self) -> Vec<Fact> {
        let settings = self.core.settings();
        let on_soloist = self.on_soloist();
        if !on_soloist && self.ctl.devices.elsewhere().is_some() {
            return Vec::new();
        }
        let mut changes = Vec::new();
        let mut facts;
        if on_soloist {
            let version = self.core.soloist_about().map(|about| about.version).unwrap_or_default();
            facts = vec![fact("Player", format!("Spotify Soloist {version}").trim_end().to_string())];
            facts.extend(soloist(settings.soloist_quality, self.engine.quality));
            if settings.soloist_normalisation {
                changes.push("Normalize volume");
            }
        } else {
            facts = vec![fact("Player", Engine::BuiltIn.label())];
            facts.extend(built_in(self.engine.kbps, self.player.codec, self.player.bitrate, &self.stream));
            if self.engine.levelling {
                changes.push("Volume levelling");
            }
            if self.ctl.eq.settings.enabled {
                changes.push("Equalizer");
            }
        }
        let speakers = settings.speakers.as_ref().map(|s| s.name.clone());
        let speakers = if on_soloist { speakers } else { self.stream.device.clone().or(speakers) };
        facts.push(fact("Speakers", speakers.unwrap_or_else(|| "The computer's default".into())));
        facts.push(fact("Changes the sound", if changes.is_empty() { "Nothing but the volume".into() } else { changes.join(", ") }));
        facts
    }

    /// All of it as text, for a friend or a bug report, with what Soloist's own log says.
    pub fn stats_text(&self) -> String {
        let mut lines = vec![format!("Spotidwid {}", env!("CARGO_PKG_VERSION"))];
        lines.extend(self.stats().into_iter().map(|f| format!("{}: {}", f.what, f.says)));
        if self.on_soloist() {
            lines.extend(self.core.soloist_words().into_iter().map(|line| format!("Soloist's log: {line}")));
        }
        lines.join("\n")
    }

    /// Looks again at what the built-in player really plays.
    pub(super) fn stats_look(&mut self) {
        if !self.demo {
            self.stream = self.core.stream().unwrap_or_default();
        }
    }

    /// Looks now and then, while they're seen and something plays here.
    pub(super) fn stats_subscription(&self) -> Option<Subscription<Message>> {
        let looks = self.stats_on_screen() && self.player.playing && !self.on_soloist() && !self.demo;
        looks.then(|| time::every(EVERY).map(|_| Message::Panel(Pnl::StatsLook)))
    }

    /// Shows them, where they can be seen, or hides them.
    pub(super) fn stats_show(&mut self, on: bool) {
        self.prefs.stats = on;
        if on && self.prefs.now_shows.lyrics() {
            self.prefs.now_shows = NowShows::default();
        }
        self.stats_look();
        self.save_prefs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spotidwid_core::output::Taken;

    fn says(facts: &[Fact]) -> Vec<(&str, bool)> {
        facts.iter().map(|f| (f.says.as_str(), f.less)).collect()
    }

    #[test]
    fn less_than_asked_for_stands_out() {
        assert_eq!(says(&soloist(4, Some(Quality::High))), [("Very high, about 320 kbps", false), ("High, about 160 kbps", true)]);
        assert_eq!(says(&soloist(5, Some(Quality::Lossless(Some(24))))), [("Lossless", false), ("Lossless, 24-bit", false)]);
        assert_eq!(says(&soloist(3, None))[1], ("Soloist doesn't say yet", false));
    }

    #[test]
    fn the_file_is_measured_once_it_is_here() {
        let mut stream = Stream { duration_ms: 200_000, taken: Some(Taken { rate: 48_000, channels: 2, sample: "f32".into() }), ..Stream::default() };
        assert_eq!(says(&built_in(320, "Ogg Vorbis", 160, &stream)), [("320 kbps", false), ("Ogg Vorbis, 160 kbps", true), ("Once the whole song is here", false), ("44.1 kHz, stereo", false), ("48 kHz, stereo, 32-bit float", false)]);
        stream.bytes = Some(4_000_000);
        assert_eq!(built_in(160, "Ogg Vorbis", 160, &stream)[2].says, "160 kbps on average, 4.0 MB");
    }
}
