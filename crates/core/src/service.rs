//! `Core`: everything the interface talks to, in one place. This replaces
//! the Tauri command layer of the old app (`src-tauri/src/lib.rs`): the same
//! operations, as plain async methods with no UI types.
use crate::analysis::{Analyzer, Moment, News};
use crate::auth::{self, Grant, Kind};
use crate::config::{self, Settings};
use crate::engine::{self, Engine, PlayerState};
use crate::eq::{EqSettings, Equalizer};
use crate::events::Events;
use crate::lyrics::{self, Lyrics};
use crate::queue::{Item, List, Repeat, Snapshot};
use crate::secrets;
use crate::soloist::{self, Soloist};
use crate::web::WebApi;
use anyhow::{anyhow, bail, Result};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The folder name the Tauri app used, so settings and caches carry over.
pub const APP_ID: &str = "com.dwidar.spotidwid";

#[derive(Clone, Debug, Default)]
pub struct AuthStatus {
    pub client_id: String,
    pub client_id_valid: bool,
    pub web: bool,
    pub playback: bool,
    pub engine_ready: bool,
    pub redirect_uri: String,
}

#[derive(Clone, Copy, Debug)]
pub enum Transport {
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    Seek(u32),
    Volume(f64),
    Shuffle(bool),
    Repeat(Repeat),
}

pub struct Core {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    settings: Mutex<Settings>,
    pub http: reqwest::Client,
    web_grant: Arc<Grant>,
    playback_grant: Arc<Grant>,
    pub web: WebApi,
    engine: tokio::sync::Mutex<Option<Arc<Engine>>>,
    pub analyzer: Arc<Analyzer>,
    soloist: Arc<Soloist>,
    eq: Arc<Equalizer>,
    events: Events,
}

/// Loads `.env` files without overriding variables that are already set. The
/// first file to set a variable wins: next to the executable, then the
/// settings folder, then the current folder (the repo when running from source).
pub fn load_env_files(config_dir: Option<&Path>) {
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        let _ = dotenvy::from_path(dir.join(".env"));
    }
    if let Some(dir) = config_dir {
        let _ = dotenvy::from_path(dir.join(".env"));
    }
    let _ = dotenvy::dotenv();
}

pub fn default_dirs() -> (PathBuf, PathBuf) {
    let config = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join(APP_ID);
    let cache = dirs::cache_dir().unwrap_or_else(|| PathBuf::from(".")).join(APP_ID);
    (config, cache)
}

fn options(settings: &Settings) -> engine::Options {
    engine::Options { kbps: settings.bitrate, levelling: settings.normalisation, crossfade: settings.crossfade.clamp(0.0, engine::MOST_CROSSFADE) }
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

impl Core {
    pub fn new(config_dir: PathBuf, cache_dir: PathBuf, events: Events) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&config_dir)?;
        std::fs::create_dir_all(&cache_dir)?;
        load_env_files(Some(&config_dir));
        let settings = Settings::load(&config_dir);
        let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build()?;
        let web_grant = Arc::new(Grant::new(Kind::Web, settings.client_id.trim(), http.clone()));
        let playback_grant = Arc::new(Grant::new(Kind::Playback, auth::PLAYBACK_CLIENT_ID, http.clone()));
        let eq = Arc::new(Equalizer::new(settings.equalizer.clone()));
        Ok(Arc::new(Self {
            analyzer: Analyzer::new(cache_dir.join("waveforms")),
            web: WebApi::new(http.clone(), web_grant.clone()),
            config_dir,
            cache_dir,
            settings: Mutex::new(settings),
            http,
            web_grant,
            playback_grant,
            engine: tokio::sync::Mutex::new(None),
            soloist: Arc::new(Soloist::default()),
            eq,
            events,
        }))
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().clone()
    }

    /// Saves the Client ID of your developer app. A different one signs the
    /// library out: its sign-in belongs to the old app.
    pub fn set_client_id(&self, id: &str) -> Result<()> {
        let id = id.trim();
        if !id.is_empty() && !config::looks_like_client_id(id) {
            bail!("A Client ID is 32 letters and numbers, from your app in the Spotify developer dashboard.");
        }
        self.update_settings(|s| s.client_id = id.to_string())?;
        self.web_grant.set_client_id(id);
        Ok(())
    }

    /// Changes settings and saves them; if that fails, nothing has changed.
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut settings = self.settings.lock();
        let mut changed = settings.clone();
        change(&mut changed);
        changed.save(&self.config_dir)?;
        *settings = changed;
        Ok(())
    }

    pub async fn auth_status(&self) -> AuthStatus {
        let client_id = self.settings.lock().client_id.clone();
        AuthStatus {
            client_id_valid: config::looks_like_client_id(&client_id),
            client_id,
            web: self.web_grant.has_refresh_token(),
            playback: self.playback_grant.has_refresh_token(),
            engine_ready: self.engine.lock().await.is_some(),
            redirect_uri: Kind::Web.redirect_uri(),
        }
    }

    /// Opens the browser at Spotify's consent page (through `open`) and waits
    /// for the redirect.
    pub async fn sign_in(&self, kind: Kind, open: impl Fn(&str)) -> Result<()> {
        let grant = if kind == Kind::Playback { &self.playback_grant } else { &self.web_grant };
        grant.sign_in(open).await
    }

    pub async fn sign_out(&self) -> Result<()> {
        if let Some(engine) = self.engine.lock().await.take() {
            engine.shutdown();
        }
        self.web_grant.forget()?;
        self.playback_grant.forget()
    }

    // --- Built-in player -----------------------------------------------------

    pub async fn engine_start(&self) -> Result<PlayerState> {
        let mut slot = self.engine.lock().await;
        if let Some(engine) = slot.as_ref() {
            return Ok(engine.state());
        }
        let s = self.settings();
        let (events, grant, analyzer) = (self.events.clone(), self.playback_grant.clone(), self.analyzer.clone());
        let engine = Engine::start(events, grant, analyzer, self.eq.clone(), self.cache_dir.clone(), options(&s), s.volume).await?;
        let state = engine.state();
        *slot = Some(engine);
        Ok(state)
    }

    /// The built-in player as it is, connected or not.
    async fn player(&self) -> Result<Arc<Engine>> {
        let engine = self.engine.lock().await.clone();
        engine.ok_or_else(|| anyhow!("The built-in player isn't set up yet. Choose \"Set up playback here\"."))
    }

    /// The built-in player with its connection to Spotify, for loading songs.
    async fn engine(&self) -> Result<Arc<Engine>> {
        let engine = self.player().await?;
        engine.ensure_session().await?;
        Ok(engine)
    }

    pub async fn player_state(&self) -> PlayerState {
        match self.engine.lock().await.as_ref() {
            Some(engine) => engine.state(),
            None => PlayerState::default(),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.engine.try_lock().ok().and_then(|slot| slot.as_ref().map(|e| e.is_playing())).unwrap_or(false)
    }

    pub async fn play_context(&self, items: Vec<Item>, start: usize, name: Option<String>, uri: Option<String>, position_ms: u32) -> Result<()> {
        self.engine().await?.play_context(items, start, name, uri, position_ms);
        Ok(())
    }

    pub async fn queue(&self) -> Snapshot {
        match self.engine.lock().await.as_ref() {
            Some(engine) => engine.snapshot(),
            None => Snapshot::default(),
        }
    }

    pub async fn queue_add(&self, items: Vec<Item>, next: bool) -> Result<()> {
        let engine = self.player().await?;
        let start_now = engine.queue.lock().current().is_none();
        if start_now {
            return self.play_context(items, 0, None, None, 0).await;
        }
        if next {
            engine.queue.lock().play_next(items);
        } else {
            engine.queue.lock().add(items);
        }
        engine.emit_queue();
        Ok(())
    }

    pub async fn queue_move(&self, from_list: List, from: usize, to_list: List, to: usize) -> Result<()> {
        let engine = self.player().await?;
        engine.queue.lock().move_item(from_list, from, to_list, to);
        engine.emit_queue();
        Ok(())
    }

    pub async fn queue_remove(&self, list: List, index: usize) -> Result<()> {
        let engine = self.player().await?;
        engine.queue.lock().remove(list, index);
        engine.emit_queue();
        Ok(())
    }

    pub async fn queue_clear(&self) -> Result<()> {
        let engine = self.player().await?;
        engine.queue.lock().clear_queue();
        engine.emit_queue();
        Ok(())
    }

    pub async fn queue_jump(&self, list: List, index: usize) -> Result<()> {
        self.engine().await?.jump(list, index);
        Ok(())
    }

    pub async fn transport(&self, action: Transport) -> Result<()> {
        if let Transport::Volume(v) = action {
            // Kept for the next start even if there's no player yet.
            self.update_settings(|s| s.volume = v.clamp(0.0, 1.0))?;
        }
        let engine = match self.player().await {
            Err(_) if matches!(action, Transport::Volume(_)) => return Ok(()),
            engine => engine?,
        };
        let needs_spotify = match action {
            Transport::Toggle => !engine.is_playing(),
            Transport::Play | Transport::Next | Transport::Previous => true,
            // These have to work without a connection, pausing above all.
            _ => false,
        };
        if needs_spotify {
            engine.ensure_session().await?;
        }
        match action {
            Transport::Toggle => engine.toggle(),
            Transport::Play => engine.play(),
            Transport::Pause => engine.pause(),
            Transport::Next => engine.next(),
            Transport::Previous => engine.previous(),
            Transport::Seek(ms) => engine.seek(ms),
            Transport::Volume(v) => engine.set_volume(v),
            Transport::Shuffle(on) => engine.set_shuffle(on),
            Transport::Repeat(r) => engine.set_repeat(r),
        }
        Ok(())
    }

    /// Pauses the built-in player when the song playing has ended, or
    /// doesn't after all. It says so with `Event::PausedAfterSong`.
    pub async fn pause_after_song(&self, on: bool) {
        if let Some(engine) = self.engine.lock().await.as_ref() {
            engine.pause_after_song(on);
        }
    }

    /// Changes settings, and has the player follow them if it should.
    pub async fn update_playback(&self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        self.update_settings(change)?;
        if let Some(engine) = self.engine.lock().await.as_ref() {
            engine.set_options(options(&self.settings()));
        }
        Ok(())
    }

    // --- Analyser, lyrics, equalizer ---------------------------------------

    pub fn waveform(&self, track_id: &str) -> Vec<f32> {
        self.analyzer.waveform(track_id)
    }

    /// Whether the waveform covers the whole song, measured from its file.
    pub fn waveform_full(&self, track_id: &str) -> bool {
        self.analyzer.has_full(track_id)
    }

    /// What can be heard now, for the visualisers.
    pub fn hear(&self) -> Moment {
        self.analyzer.hear()
    }

    /// What's new in the waveform of the song playing.
    pub fn waveform_news(&self) -> News {
        self.analyzer.news()
    }

    /// Spotify's lyrics first, then LRCLIB, as the lyrics-source setting says.
    pub async fn lyrics(&self, item: &Item) -> Lyrics {
        let pref = self.settings.lock().lyrics_source.clone();
        if pref == "off" || item.uri.starts_with("spotify:episode:") {
            return Lyrics::default();
        }
        if pref != "lrclib" {
            if let Some(raw) = self.spotify_lyrics(item.track_id()).await {
                let lines = lyrics::parse_spotify(&raw);
                if !lines.is_empty() {
                    return Lyrics { lines, source: "Spotify".into() };
                }
            }
        }
        if pref != "spotify" {
            if let Ok(lines) = lyrics::lrclib(&self.http, item).await {
                if !lines.is_empty() {
                    return Lyrics { lines, source: "LRCLIB".into() };
                }
            }
        }
        Lyrics::default()
    }

    async fn spotify_lyrics(&self, track_id: &str) -> Option<String> {
        let engine = self.engine.lock().await.clone()?;
        let id = librespot_core::SpotifyId::from_base62(track_id).ok()?;
        let bytes = engine.session().spclient().get_lyrics(&id).await.ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// What the people you follow are listening to, newest first. Spotify's
    /// own (unofficial) friend feed, read with the playback session, so it
    /// needs playback set up here.
    pub async fn friend_activity(&self) -> Result<Vec<crate::friends::Friend>> {
        let engine = self.engine().await?;
        crate::friends::fetch(&engine.session()).await
    }

    /// Applies equalizer settings straight away and saves them.
    pub fn set_equalizer(&self, equalizer: EqSettings) -> Result<EqSettings> {
        let equalizer = equalizer.sanitized();
        self.eq.set(equalizer.clone());
        self.update_settings(|s| s.equalizer = equalizer.clone())?;
        Ok(equalizer)
    }

    // --- Secrets and Soloist -------------------------------------------------

    pub fn secret_status(&self) -> secrets::Status {
        secrets::status()
    }

    /// Saves (or, with an empty value, removes) a secret in the OS credential store.
    pub fn set_secret(&self, secret: secrets::Secret, value: &str) -> Result<secrets::Status> {
        secrets::set(secret, value)?;
        if secret == secrets::Secret::ClientSecret {
            // The library sign-in has to be redone with (or without) the secret.
            self.web_grant.forget()?;
        }
        Ok(secrets::status())
    }

    pub fn soloist_status(&self) -> soloist::Status {
        let path = self.settings.lock().soloist_path.clone();
        self.soloist.status(&path)
    }

    pub async fn soloist_start(&self) -> Result<soloist::Status> {
        let (path, name) = {
            let s = self.settings.lock();
            (s.soloist_path.clone(), s.soloist_device_name.clone())
        };
        let soloist = self.soloist.clone();
        let events = self.events.clone();
        let worker_path = path.clone();
        tokio::task::spawn_blocking(move || soloist.start(&events, &worker_path, &name)).await??;
        Ok(self.soloist.status(&path))
    }

    pub fn soloist_stop(&self) -> soloist::Status {
        self.soloist.stop();
        self.soloist_status()
    }

    // --- Housekeeping --------------------------------------------------------

    pub fn cache_bytes(&self) -> u64 {
        dir_size(&self.cache_dir.join("audio")) + dir_size(&self.cache_dir.join("waveforms"))
    }

    /// Deletes downloaded audio (and optionally saved waveforms). Safe while
    /// playing: files in use are skipped and the cache refills as you listen.
    pub fn clear_cache(&self, waveforms: bool) -> u64 {
        let mut dirs = vec![self.cache_dir.join("audio").join("files")];
        if waveforms {
            dirs.push(self.cache_dir.join("waveforms"));
        }
        let before: u64 = dirs.iter().map(|d| dir_size(d)).sum();
        for dir in &dirs {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
                }
            }
        }
        let after: u64 = dirs.iter().map(|d| dir_size(d)).sum();
        before.saturating_sub(after)
    }

    /// Saves the waveform being recorded and stops Soloist. Call on exit.
    pub fn shutdown(&self) {
        self.analyzer.flush();
        self.soloist.stop();
        if let Ok(slot) = self.engine.try_lock() {
            if let Some(engine) = slot.as_ref() {
                engine.shutdown();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_in_a_temp_dir() {
        let dir = std::env::temp_dir().join(format!("spotidwid-test-{}", rand::random::<u32>()));
        let core = Core::new(dir.join("config"), dir.join("cache"), crate::events::ignore()).unwrap();
        core.update_settings(|s| s.volume = 0.25).unwrap();
        assert_eq!(Settings::load(&dir.join("config")).volume, 0.25);
        assert!(core.set_client_id("nope").is_err());
        assert_eq!(core.settings().client_id, Settings::load(&dir.join("config")).client_id);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_that_cannot_be_saved_stay_as_they_were() {
        let dir = std::env::temp_dir().join(format!("spotidwid-test-{}", rand::random::<u32>()));
        let core = Core::new(dir.join("config"), dir.join("cache"), crate::events::ignore()).unwrap();
        // A folder where the file should go.
        std::fs::create_dir_all(Settings::path(&dir.join("config")).join("in the way")).unwrap();
        assert!(core.update_settings(|s| s.engine = "soloist".into()).is_err());
        assert_eq!(core.settings().engine, "librespot");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_volume_is_kept_before_the_player_is_set_up() {
        let dir = std::env::temp_dir().join(format!("spotidwid-test-{}", rand::random::<u32>()));
        let core = Core::new(dir.join("config"), dir.join("cache"), crate::events::ignore()).unwrap();
        core.transport(Transport::Volume(0.4)).await.unwrap();
        assert!(core.transport(Transport::Play).await.is_err());
        assert_eq!(Settings::load(&dir.join("config")).volume, 0.4);
        let _ = std::fs::remove_dir_all(dir);
    }
}
