//! `Core`: everything the interface talks to, in one place,
//! as plain async methods with no UI types.
use crate::analysis::{Analyzer, Moment, News};
use crate::auth::{self, Grant, Kind};
use crate::config::{self, Settings};
use crate::engine::{self, Engine, PlayerState};
use crate::eq::{EqSettings, Equalizer};
use crate::events::Events;
use crate::lyrics::{self, Lyrics};
use crate::queue::{Item, List, Repeat, Snapshot};
use crate::secrets::{self, Secret};
use crate::soloist::{self, Soloist};
use crate::web::WebApi;
use anyhow::{anyhow, bail, Result, ensure};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The folder settings and caches have been in since the first version.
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

#[derive(Clone, Copy, Debug, PartialEq)]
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
    soloist: Soloist,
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
        // On Windows the settings folder may follow the user around a network: the program stays here.
        let soloist_dir = if cfg!(windows) { &cache_dir } else { &config_dir }.join("soloist");
        Ok(Arc::new(Self {
            soloist: Soloist::new(soloist_dir, http.clone(), events.clone()),
            analyzer: Analyzer::new(cache_dir.join("waveforms")),
            web: WebApi::new(http.clone(), web_grant.clone()),
            config_dir,
            cache_dir,
            settings: Mutex::new(settings),
            http,
            web_grant,
            playback_grant,
            engine: tokio::sync::Mutex::new(None),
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
    /// for the redirect. Beginning again drops the one waiting, which is then false.
    pub async fn sign_in(&self, kind: Kind, open: impl Fn(&str)) -> Result<bool> {
        let grant = if kind == Kind::Playback { &self.playback_grant } else { &self.web_grant };
        let result = grant.sign_in(open).await;
        match &result {
            Ok(true) => log::info!("signed in for {kind:?}"),
            Ok(false) => log::info!("the sign-in for {kind:?} was started again"),
            Err(e) => log::warn!("the sign-in for {kind:?} failed: {e:#}"),
        }
        result
    }

    pub async fn sign_out(&self) -> Result<()> {
        if let Some(engine) = self.engine.lock().await.take() {
            engine.shutdown();
        }
        // Soloist's sign-in and its key belong to the account as well.
        self.soloist.forget().await;
        let _ = secrets::clear(Secret::SoloistApiKey);
        self.web_grant.forget()?;
        self.playback_grant.forget()
    }

    // --- Built-in player -----------------------------------------------------

    pub async fn engine_start(&self) -> Result<PlayerState> {
        let mut slot = self.engine.lock().await;
        if let Some(engine) = slot.as_ref().filter(|e| !e.is_broken()) {
            return Ok(engine.state());
        }
        if let Some(broken) = slot.take() {
            broken.shutdown();
        }
        let s = self.settings();
        log::info!("starting the built-in player");
        let engine = Engine::start(
            self.events.clone(),
            self.playback_grant.clone(),
            self.analyzer.clone(),
            self.eq.clone(),
            self.cache_dir.clone(),
            engine::Options { kbps: s.bitrate, normalisation: s.normalisation, gapless: s.gapless, volume: s.volume },
        )
        .await
        .inspect_err(|e| log::warn!("the built-in player didn't start: {e:#}"))?;
        log::info!("the built-in player is ready");
        let state = engine.state();
        *slot = Some(engine);
        Ok(state)
    }

    /// The built-in player as it is, connected or not.
    async fn player(&self) -> Result<Arc<Engine>> {
        let engine = self.engine.lock().await.clone().filter(|e| !e.is_broken());
        engine.ok_or_else(|| anyhow!("The built-in player isn't set up yet. Choose \"Set up playback here\"."))
    }

    /// The built-in player, started if it isn't there although playback is
    /// signed in: its start failed before, and may work now. Not while
    /// Spotify Soloist plays instead.
    async fn started(&self) -> Result<Arc<Engine>> {
        // Two players at once: never. What this one still plays can be stopped.
        ensure!(self.settings.lock().engine != "soloist", "That doesn't work with Spotify Soloist");
        let engine = self.player().await;
        if engine.is_ok() || !self.playback_grant.has_refresh_token() {
            return engine;
        }
        self.engine_start().await.map_err(|e| anyhow!("Playback couldn't start: {e:#}"))?;
        let engine = self.player().await?;
        // The interface learns from this that there's a player now.
        engine.emit_state();
        Ok(engine)
    }

    /// The built-in player with its connection to Spotify, for loading songs.
    async fn engine(&self) -> Result<Arc<Engine>> {
        let engine = self.started().await?;
        engine.ensure_session().await?;
        Ok(engine)
    }

    pub async fn player_state(&self) -> PlayerState {
        match self.engine.lock().await.as_ref() {
            Some(engine) => engine.state(),
            None => PlayerState::default(),
        }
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
        let engine = self.started().await?;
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
        let engine = match (self.player().await, action) {
            (Err(_), Transport::Volume(_)) => return Ok(()),
            (Ok(engine), Transport::Toggle) if engine.is_playing() => engine,
            (_, Transport::Toggle | Transport::Play | Transport::Next | Transport::Previous) => self.started().await?,
            (engine, _) => engine?,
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
        let engine = self.player().await?;
        engine.ensure_session().await?;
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

    /// Starts Spotify Soloist, anew if it runs. What becomes of it comes as `Event::Soloist`.
    pub async fn soloist_start(&self, run: u64) {
        let start = {
            let s = self.settings.lock();
            soloist::Start { run, device_name: s.soloist_device_name.clone(), volume: s.volume }
        };
        self.soloist.start(start).await;
    }

    /// Stops it and forgets its sign-in, so that it can be paired anew.
    pub async fn soloist_forget(&self) {
        self.soloist.forget().await;
    }

    pub async fn soloist_stop(&self) {
        self.soloist.stop().await;
    }

    // --- Housekeeping --------------------------------------------------------

    /// Saves the waveform being recorded and stops Soloist. Call on exit.
    pub fn shutdown(&self) {
        self.analyzer.flush();
        self.soloist.close();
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
        // With Spotify Soloist as the player, Play never starts this one, signed in or not.
        core.update_settings(|s| s.engine = "soloist".into()).unwrap();
        assert!(core.transport(Transport::Play).await.unwrap_err().to_string().contains("Soloist"));
        assert!(core.engine.lock().await.is_none());
        assert_eq!(Settings::load(&dir.join("config")).volume, 0.4);
        let _ = std::fs::remove_dir_all(dir);
    }
}
