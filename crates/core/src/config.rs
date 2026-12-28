//! Settings kept in the app's config folder as JSON. Secrets (refresh tokens)
//! never go here: they live in the OS credential store (see `auth.rs`).
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Your Spotify developer app's Client ID (32 hex digits). Can also come
    /// from the SPOTIDWID_CLIENT_ID environment variable or a `.env` file.
    pub client_id: String,
    /// 96, 160 or 320 kbps. 320 is the highest librespot can stream.
    pub bitrate: u16,
    /// Volume levelling: every song about as loud as the others.
    pub normalisation: bool,
    /// For how many seconds one song runs into the next, 0 for not at all.
    pub crossfade: f32,
    /// Similar songs play on when a list has ended.
    pub autoplay: bool,
    /// "glass" (Liquid Glass) or "classic" (Spotify-style layout).
    pub layout: String,
    /// "dark", "light" or "system".
    pub appearance: String,
    pub accent: String,
    /// 0.0 - 1.0
    pub volume: f64,
    /// "librespot" (built-in) or "soloist" (Spotify Soloist, see soloist.rs).
    pub engine: String,
    /// The last Winamp skin file loaded, if any.
    pub skin_path: Option<String>,
    pub window_effect: String,
    /// Soloist has been set up here: it only has to be started.
    pub soloist_ready: bool,
    /// How good Soloist may play (`soloist::LEVELS`), and whether it brings songs to a like loudness.
    pub soloist_quality: u8,
    pub soloist_normalisation: bool,
    /// The speakers to play on. `None`: the computer's default ones.
    pub speakers: Option<crate::speakers::Speakers>,
    /// The Spotify Connect name Soloist announces itself with. Empty: one of Spotidwid's.
    pub soloist_device_name: String,
    /// The close button hides Spotidwid in the tray and music keeps playing.
    pub close_to_tray: bool,
    /// A system notification when the song changes while the window is hidden.
    pub notifications: bool,
    /// "home", "library", "liked" or "last".
    pub start_page: String,
    /// The page open when Spotidwid last closed (for start_page = "last").
    pub last_route: Option<String>,
    /// "auto" (Spotify, then LRCLIB), "spotify", "lrclib" or "off".
    pub lyrics_source: String,
    /// Lyrics light up word by word where the times of the words are known.
    /// LRCLIB is asked for them, unless `lyrics_source` is "spotify".
    pub lyrics_words: bool,
    pub equalizer: crate::eq::EqSettings,
    /// The same for every output device it has played on, by the device's id.
    pub equalizers: std::collections::BTreeMap<String, crate::eq::EqSettings>,
    /// Interface preferences only the interface reads (theme details, fonts,
    /// density, custom CSS...). Kept as free-form JSON so the interface can
    /// add options without a core change.
    pub ui: serde_json::Value,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            bitrate: 320,
            normalisation: false,
            soloist_quality: crate::soloist::BEST,
            soloist_normalisation: true,
            crossfade: 0.0,
            autoplay: true,
            layout: "glass".into(),
            appearance: "dark".into(),
            accent: "#fa2d48".into(),
            volume: 0.8,
            engine: "librespot".into(),
            skin_path: None,
            window_effect: "mica".into(),
            soloist_ready: false,
            speakers: None,
            soloist_device_name: String::new(),
            close_to_tray: false,
            notifications: false,
            start_page: "home".into(),
            last_route: None,
            lyrics_source: "auto".into(),
            lyrics_words: true,
            equalizer: crate::eq::EqSettings::default(),
            equalizers: Default::default(),
            ui: serde_json::Value::Object(Default::default()),
        }
    }
}

impl Settings {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("settings.json")
    }

    pub fn load(dir: &Path) -> Self {
        let path = Self::path(dir);
        let mut settings = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                log::warn!("settings.json has a mistake in it ({e}); the original is kept as settings.json.bak");
                let _ = std::fs::copy(&path, dir.join("settings.json.bak"));
                Self::salvage(&text)
            }),
            Err(_) => Self::default(),
        };
        if settings.soloist_quality == 0 {
            // "Automatic", as it once was: what Spotify picked wasn't the best.
            settings.soloist_quality = crate::soloist::BEST;
        }
        if let Ok(id) = std::env::var("SPOTIDWID_CLIENT_ID") {
            if settings.client_id.trim().is_empty() && !id.trim().is_empty() {
                settings.client_id = id.trim().to_string();
            }
        }
        settings
    }

    /// What can be read of a file with a mistake in it: a value that doesn't
    /// fit goes back to its default, the others stay.
    fn salvage(text: &str) -> Self {
        let mut good = Self::default();
        let Ok(serde_json::Value::Object(saved)) = serde_json::from_str(text) else { return good };
        for (key, value) in saved {
            let Ok(serde_json::Value::Object(mut whole)) = serde_json::to_value(&good) else { continue };
            whole.insert(key, value);
            if let Ok(better) = serde_json::from_value(serde_json::Value::Object(whole)) {
                good = better;
            }
        }
        good
    }

    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join("settings.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, Self::path(dir))?;
        Ok(())
    }
}

pub fn looks_like_client_id(id: &str) -> bool {
    let id = id.trim();
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_in_the_file_costs_only_that_setting() {
        let id = "0123456789abcdef0123456789abcdef";
        let s = Settings::salvage(&format!(r#"{{"client_id":"{id}","volume":"loud","start_page":"last","ui":{{"native":{{"look":"clean"}}}}}}"#));
        assert_eq!((s.client_id.as_str(), s.start_page.as_str(), s.volume), (id, "last", Settings::default().volume));
        assert_eq!(s.ui["native"]["look"], "clean");
        // Half a file: nothing to go by.
        assert_eq!(Settings::salvage(r#"{"client_id":"01"#).client_id, "");
    }

    #[test]
    fn soloist_is_asked_for_the_best_unless_less_was_chosen() {
        let dir = std::env::temp_dir().join(format!("spotidwid-config-best-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (saved, now) in [("{}", 5), (r#"{"soloist_quality":0}"#, 5), (r#"{"soloist_quality":3}"#, 3)] {
            std::fs::write(Settings::path(&dir), saved).unwrap();
            assert_eq!(Settings::load(&dir).soloist_quality, now);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_file_is_kept_beside_the_new_one() {
        let dir = std::env::temp_dir().join(format!("spotidwid-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(Settings::path(&dir), "{oops").unwrap();
        assert_eq!(Settings::load(&dir).bitrate, 320);
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.bak")).unwrap(), "{oops");
        let _ = std::fs::remove_dir_all(dir);
    }
}
