//! Settings kept in the app's config folder as JSON. Secrets (refresh tokens)
//! never go here: they live in the OS credential store (see `auth.rs`).
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Your Spotify developer app's Client ID (32 hex digits). Can also come
    /// from the SPOTIDWID_CLIENT_ID environment variable or a `.env` file.
    pub client_id: String,
    /// 96, 160 or 320 kbps. 320 is the highest librespot can stream.
    pub bitrate: u16,
    pub normalisation: bool,
    pub gapless: bool,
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
    /// Full path to Spotify Soloist (soloist.exe). Empty: look next to
    /// Spotidwid, then on PATH.
    pub soloist_path: String,
    /// The Spotify Connect name Soloist announces itself with.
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
    pub equalizer: crate::eq::EqSettings,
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
            gapless: true,
            layout: "glass".into(),
            appearance: "dark".into(),
            accent: "#fa2d48".into(),
            volume: 0.8,
            engine: "librespot".into(),
            skin_path: None,
            window_effect: "mica".into(),
            soloist_path: String::new(),
            soloist_device_name: "Spotidwid".into(),
            close_to_tray: false,
            notifications: false,
            start_page: "home".into(),
            last_route: None,
            lyrics_source: "auto".into(),
            equalizer: crate::eq::EqSettings::default(),
            ui: serde_json::Value::Object(Default::default()),
        }
    }
}

impl Settings {
    pub fn path(dir: &PathBuf) -> PathBuf {
        dir.join("settings.json")
    }

    pub fn load(dir: &PathBuf) -> Self {
        let mut settings: Settings = std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        if let Ok(id) = std::env::var("SPOTIDWID_CLIENT_ID") {
            if settings.client_id.trim().is_empty() && !id.trim().is_empty() {
                settings.client_id = id.trim().to_string();
            }
        }
        settings
    }

    pub fn save(&self, dir: &PathBuf) -> anyhow::Result<()> {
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
