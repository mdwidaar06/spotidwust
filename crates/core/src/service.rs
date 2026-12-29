//! `Core`: everything the interface talks to, in one place,
//! as plain async methods with no UI types.
use crate::analysis::{Analyzer, Moment, News};
use crate::auth::{self, Grant, Kind};
use crate::config::{self, Settings};
use crate::engine::{self, Engine, PlayerState};
use crate::eq::{EqSettings, Equalizer};
use crate::events::{Event, Events};
use crate::jam::{Dial, Host, Jam, Player, Remote};
use crate::lyrics::{self, Lyrics};
use crate::kept::Kept;
use crate::queue::{Item, List, Repeat, Snapshot};
use crate::secrets::{self, Secret};
use crate::soloist::{self, Soloist};
use crate::speakers::{self, Speakers};
use crate::web::WebApi;
use anyhow::{anyhow, bail, ensure, Context as _, Result};
use librespot_core::Session;
use parking_lot::Mutex;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// How long the player's connection has to answer before the Web API is asked.
const PATIENCE: Duration = Duration::from_secs(12);

/// How long it has to itself with an artist's releases, before the Web API is asked as well.
const HEAD_START: Duration = Duration::from_secs(4);

/// What `best` finds, or `other`, which starts when that fails or `head_start`
/// is over: whichever has something first.
async fn first_with_something<T>(
    best: impl Future<Output = Result<Vec<T>>>,
    head_start: Duration,
    other: impl Future<Output = crate::web::ApiResult<Vec<T>>>,
) -> crate::web::ApiResult<Vec<T>> {
    let (mut best, mut other) = (std::pin::pin!(best), std::pin::pin!(other));
    match tokio::time::timeout(head_start, &mut best).await {
        Ok(Ok(found)) => return Ok(found),
        Ok(Err(e)) => {
            log::info!("an artist's releases over the player's connection: {e:#}");
            return other.await;
        }
        Err(_) => log::info!("an artist's releases take long over the player's connection"),
    }
    tokio::select! {
        found = &mut best => match found {
            Ok(found) => Ok(found),
            Err(e) => {
                log::info!("an artist's releases over the player's connection: {e:#}");
                other.await
            }
        },
        found = &mut other => match found {
            Ok(found) if !found.is_empty() => Ok(found),
            // The player's connection may still tell.
            nothing => best.await.or(nothing),
        },
    }
}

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

/// How long settings wait for more changes before they are saved.
const SAVE_AFTER: Duration = Duration::from_millis(400);

/// Settings on their way to the disk.
#[derive(Default)]
struct Saving {
    /// Some are still to be saved.
    due: AtomicBool,
    /// Held while the file is written. Taken before the settings themselves.
    file: Mutex<()>,
}

impl Saving {
    fn save(&self, settings: &Mutex<Settings>, dir: &Path) {
        let _file = self.file.lock();
        if !self.due.swap(false, Ordering::AcqRel) {
            return;
        }
        // Copied first, so that nobody waits for the disk.
        let now = settings.lock().clone();
        if let Err(e) = now.save(dir) {
            log::warn!("couldn't save settings: {e}");
        }
    }
}

pub struct Core {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    settings: Arc<Mutex<Settings>>,
    saving: Arc<Saving>,
    /// What played last, until a player has taken it over.
    kept: Mutex<Option<Kept>>,
    pub http: reqwest::Client,
    web_grant: Arc<Grant>,
    playback_grant: Arc<Grant>,
    pub web: Arc<WebApi>,
    engine: tokio::sync::Mutex<Option<Arc<Engine>>>,
    /// The connection to ask over while the built-in player isn't there.
    asking: Arc<tokio::sync::Mutex<Option<Session>>>,
    /// Held while Soloist's queue is changed.
    editing: tokio::sync::Mutex<()>,
    pub analyzer: Arc<Analyzer>,
    soloist: Arc<Soloist>,
    /// The Jam this app is in.
    jam: Mutex<Option<Arc<Jam>>>,
    /// The Jam started here.
    host: Mutex<Option<Arc<Host>>>,
    /// The built-in player does something else now.
    changed: Arc<tokio::sync::Notify>,
    /// Held while one is joined.
    joining: tokio::sync::Mutex<()>,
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
    engine::Options { kbps: settings.bitrate, levelling: settings.normalisation, crossfade: settings.crossfade.clamp(0.0, engine::MOST_CROSSFADE), autoplay: settings.autoplay }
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
        let eq = Arc::new(Equalizer::new(settings.equalizer.clone(), settings.equalizers.clone()));
        // On Windows the settings folder may follow the user around a network: the program stays here.
        let soloist_dir = if cfg!(windows) { &cache_dir } else { &config_dir }.join("soloist");
        let analyzer = Analyzer::new(cache_dir.join("waveforms"));
        Ok(Arc::new(Self {
            soloist: Arc::new(Soloist::new(soloist_dir, http.clone(), events.clone(), analyzer.clone())),
            analyzer,
            web: Arc::new(WebApi::new(http.clone(), web_grant.clone())),
            kept: Mutex::new(Kept::load(&config_dir)),
            config_dir,
            cache_dir,
            settings: Arc::new(Mutex::new(settings)),
            saving: Arc::default(),
            http,
            web_grant,
            playback_grant,
            engine: tokio::sync::Mutex::new(None),
            asking: Arc::default(),
            editing: Default::default(),
            jam: Default::default(),
            host: Default::default(),
            changed: Default::default(),
            joining: Default::default(),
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
        let _file = self.saving.file.lock();
        let mut settings = self.settings.lock();
        let mut changed = settings.clone();
        change(&mut changed);
        changed.save(&self.config_dir)?;
        *settings = changed;
        Ok(())
    }

    /// Changes settings at once and saves them a moment later, on a thread of
    /// its own: a disk or a virus scanner may take its time. Several changes
    /// in a row are saved together.
    pub fn update_settings_soon(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.lock());
        if self.saving.due.swap(true, Ordering::AcqRel) {
            return;
        }
        let (settings, saving, dir) = (self.settings.clone(), self.saving.clone(), self.config_dir.clone());
        let later = move || {
            std::thread::sleep(SAVE_AFTER);
            saving.save(&settings, &dir);
        };
        if std::thread::Builder::new().name("settings".into()).spawn(later).is_err() {
            self.save_now();
        }
    }

    /// Saves what `update_settings_soon` has left to save.
    pub fn save_now(&self) {
        self.saving.save(&self.settings, &self.config_dir);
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
        self.jam_leave().await;
        if let Some(engine) = self.engine.lock().await.take() {
            engine.shutdown();
        }
        self.hang_up(Duration::ZERO).await;
        // Soloist's sign-in and its key belong to the account as well.
        self.soloist.forget().await;
        let _ = secrets::clear(Secret::SoloistApiKey);
        *self.kept.lock() = None;
        Kept::forget(&self.config_dir);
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
            *self.kept.lock() = Some(broken.kept()).filter(|k| k.queue.current().is_some());
            broken.shutdown();
        }
        self.hang_up(PATIENCE * 2).await;
        let s = self.settings();
        let kept = self.kept.lock().clone();
        log::info!("starting the built-in player");
        let (tell, changed) = (self.events.clone(), self.changed.clone());
        let events: Events = Arc::new(move |event| {
            if matches!(event, Event::PlayerState(_) | Event::Queue(_)) {
                changed.notify_one();
            }
            tell(event);
        });
        let (grant, analyzer) = (self.playback_grant.clone(), self.analyzer.clone());
        let engine = Engine::start(events, grant, analyzer, self.eq.clone(), self.cache_dir.clone(), options(&s), s.volume)
            .await
            .inspect_err(|e| log::warn!("the built-in player didn't start: {e:#}"))?;
        log::info!("the built-in player is ready");
        if let Some(kept) = kept {
            engine.restore(kept);
        }
        // As they are by now: it may have taken a while.
        let s = self.settings();
        engine.set_options(options(&s));
        engine.set_device(s.speakers.map(|s| s.id));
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

    /// A connection to Spotify to ask over: the built-in player's, or while
    /// there's no such player, as with Spotify Soloist, one that only asks.
    /// Connecting goes on when whoever asked has stopped waiting.
    async fn connection(&self) -> Result<Session> {
        if let Ok(engine) = self.player().await {
            engine.ensure_session().await?;
            return Ok(engine.session());
        }
        let (asking, grant, cache_dir) = (self.asking.clone(), self.playback_grant.clone(), self.cache_dir.clone());
        let connecting = tokio::spawn(async move {
            let mut slot = asking.lock().await;
            if let Some(session) = slot.as_ref().filter(|s| !s.is_invalid()) {
                return Ok(session.clone());
            }
            ensure!(grant.has_refresh_token(), "Spotidwid's own connection to Spotify isn't authorized");
            let session = engine::connect(&grant, &cache_dir).await?;
            *slot = Some(session.clone());
            Ok(session)
        });
        connecting.await?
    }

    /// Closes the connection that only asks, once what was asked had time `after` this to come.
    async fn hang_up(&self, after: Duration) {
        if let Some(session) = self.asking.lock().await.take() {
            if after.is_zero() {
                session.shutdown();
                return;
            }
            tokio::spawn(async move {
                tokio::time::sleep(after).await;
                session.shutdown();
            });
        }
    }

    /// The built-in player with its connection to Spotify, for loading songs.
    async fn engine(&self) -> Result<Arc<Engine>> {
        let engine = self.started().await?;
        engine.ensure_session().await?;
        Ok(engine)
    }

    /// What played when the app was closed, paused where it was, and its queue.
    pub fn last_song(&self) -> Option<(PlayerState, Snapshot)> {
        let kept = self.kept.lock().clone()?;
        let queue = kept.queue.snapshot();
        let state = PlayerState {
            position_ms: kept.position_ms,
            item: queue.current.clone(),
            volume: self.settings.lock().volume,
            shuffle: queue.shuffle,
            repeat: queue.repeat,
            ..PlayerState::default()
        };
        Some((state, queue))
    }

    pub fn kept(&self) -> Option<Kept> {
        self.kept.lock().clone()
    }

    /// Keeps the song that plays for the next start: Soloist's, or else the
    /// built-in player's. Writes a small file.
    pub fn keep_song(&self, soloists: Option<Kept>) {
        let kept = match soloists {
            Some(kept) => kept,
            // It's just starting or gone: what was kept stays.
            None => match self.engine.try_lock().ok().and_then(|slot| slot.as_ref().map(|engine| engine.kept())) {
                Some(kept) => kept,
                None => return,
            },
        };
        if kept.queue.current().is_none() {
            return;
        }
        // Locked while writing, so that two don't write at once.
        let mut last = self.kept.lock();
        if let Err(e) = kept.save(&self.config_dir) {
            log::warn!("couldn't keep the song for the next start: {e}");
        }
        *last = Some(kept);
    }

    pub async fn player_state(&self) -> PlayerState {
        match self.engine.lock().await.as_ref() {
            Some(engine) => engine.state(),
            None => self.last_song().map(|(state, _)| state).unwrap_or_default(),
        }
    }

    pub async fn play_context(&self, items: Vec<Item>, start: usize, name: Option<String>, uri: Option<String>, position_ms: u32) -> Result<()> {
        let engine = self.engine().await?;
        // Something else than the Jam's songs: that's leaving it.
        if let Some(jam) = self.jam() {
            jam.quit();
        }
        engine.play_context(items, start, name, uri, position_ms);
        Ok(())
    }

    pub async fn queue(&self) -> Snapshot {
        match self.engine.lock().await.as_ref() {
            Some(engine) => engine.snapshot(),
            None => self.last_song().map(|(_, queue)| queue).unwrap_or_default(),
        }
    }

    pub async fn queue_add(&self, items: Vec<Item>, next: bool) -> Result<()> {
        if let Some(jam) = self.jam() {
            return jam.add(&items.into_iter().map(|item| item.uri).collect::<Vec<_>>()).await;
        }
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
        self.own_queue()?;
        let engine = self.player().await?;
        engine.queue.lock().move_item(from_list, from, to_list, to);
        engine.emit_queue();
        Ok(())
    }

    pub async fn queue_remove(&self, list: List, index: usize) -> Result<()> {
        self.own_queue()?;
        let engine = self.player().await?;
        engine.queue.lock().remove(list, index);
        engine.emit_queue();
        Ok(())
    }

    pub async fn queue_clear(&self) -> Result<()> {
        self.own_queue()?;
        let engine = self.player().await?;
        engine.queue.lock().clear_queue();
        engine.emit_queue();
        Ok(())
    }

    pub async fn queue_jump(&self, list: List, index: usize) -> Result<()> {
        self.own_queue()?;
        self.engine().await?.jump(list, index);
        Ok(())
    }

    pub async fn transport(&self, action: Transport) -> Result<()> {
        if let Transport::Volume(v) = action {
            // Kept for the next start even if there's no player yet.
            self.update_settings_soon(|s| s.volume = v.clamp(0.0, 1.0));
        }
        if let Some(jam) = self.jam() {
            if let Some(done) = self.jam_transport(&jam, action).await {
                return done;
            }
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

    // --- Jams ----------------------------------------------------------------

    fn jam(&self) -> Option<Arc<Jam>> {
        self.jam.lock().clone().filter(|jam| jam.on())
    }

    fn own_queue(&self) -> Result<()> {
        ensure!(self.jam().is_none(), "In a Jam, the songs to come are the host's to change");
        Ok(())
    }

    /// Joins the Jam a link invites to. `soloist`: Spotify Soloist, as the
    /// account's devices list calls it, if that's the player chosen. Else the
    /// built-in player plays along. `Event::Jam` says how it goes.
    pub async fn jam_join(self: &Arc<Self>, link: &str, soloist: Option<String>) -> Result<crate::jam::About> {
        let _turn = self.joining.lock().await;
        self.jam_leave().await;
        let player = if self.settings.lock().engine == "soloist" {
            ensure!(self.playback_grant.has_refresh_token(), "Jams need Spotidwid's own connection to Spotify as well. Allow it first, under Settings, Player.");
            let id = soloist.context("Spotify Soloist isn't there yet. Try again in a moment.")?;
            Player::Soloist(Remote { id, soloist: self.soloist.clone(), web: self.web.clone() })
        } else {
            Player::BuiltIn(self.engine().await?)
        };
        let jam = crate::jam::join(player, self.dial(), self.events.clone(), link).await?;
        *self.jam.lock() = Some(jam.clone());
        Ok(jam.about())
    }

    /// Gives a Jam its connection to Spotify, now and whenever that's gone.
    fn dial(self: &Arc<Self>) -> Dial {
        let core = Arc::downgrade(self);
        Arc::new(move || {
            let core = core.clone();
            Box::pin(async move { core.upgrade().context("the app is closing")?.connection().await })
        })
    }

    /// Starts a Jam that others can join with a link. `here`: the built-in
    /// player plays for it. Otherwise the account's device that plays now
    /// does, such as Spotify Soloist. `Event::Jam` says how it goes.
    pub async fn jam_start(self: &Arc<Self>, here: bool) -> Result<crate::jam::About> {
        let _turn = self.joining.lock().await;
        self.jam_leave().await;
        let engine = if here { Some(self.engine().await?) } else { None };
        let host = Host::start(engine, self.changed.clone(), self.dial(), self.events.clone()).await?;
        *self.host.lock() = Some(host.clone());
        Ok(host.about())
    }

    /// Leaves the Jam, or ends the one started here.
    pub async fn jam_leave(&self) {
        let jam = self.jam.lock().take();
        if let Some(jam) = jam {
            jam.leave().await;
        }
        self.jam_end().await;
    }

    async fn jam_end(&self) {
        let host = self.host.lock().take();
        if let Some(host) = host {
            host.end().await;
        }
    }

    /// How the account's devices list calls the built-in player while it
    /// plays for a Jam.
    pub fn own_device(&self) -> String {
        engine::device_id(&self.cache_dir)
    }

    /// What the buttons do in a Jam. `None`: what they always do.
    async fn jam_transport(&self, jam: &Jam, action: Transport) -> Option<Result<()>> {
        let playing = jam.plays_here();
        let done = match action {
            Transport::Pause => {
                jam.hear(false);
                Ok(())
            }
            Transport::Toggle if playing => {
                jam.hear(false);
                Ok(())
            }
            Transport::Play | Transport::Toggle => {
                jam.hear(true);
                if jam.about().silent { Err(anyhow!("The Jam is paused. It goes on when the host plays again.")) } else { Ok(()) }
            }
            Transport::Next => jam.next().await,
            Transport::Previous => jam.previous().await,
            Transport::Seek(ms) => jam.seek(ms).await,
            Transport::Shuffle(_) | Transport::Repeat(_) => Err(anyhow!("In a Jam, that's up to the host")),
            Transport::Volume(_) => return None,
        };
        // The interface shows what it asked for: it's told how it really is.
        jam.show().await;
        Some(done)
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
        let mut lyrics = self.lyrics_as_they_come(item).await;
        if !self.settings.lock().lyrics_words {
            lyrics.lines.iter_mut().for_each(|line| line.words.clear());
        }
        lyrics
    }

    /// The same lyrics with the times of their words, if they have none yet,
    /// that's wanted, and LRCLIB has some that fit. A second step, so that
    /// lyrics never wait for it.
    pub async fn lyrics_by_word(&self, item: &Item, lyrics: &Lyrics) -> Option<Lyrics> {
        let wanted = {
            let settings = self.settings.lock();
            settings.lyrics_words && matches!(settings.lyrics_source.as_str(), "auto" | "lrclib")
        };
        if !wanted || lyrics.lines.iter().any(|line| !line.words.is_empty()) {
            return None;
        }
        let lines = crate::words::find(&self.http, item, &lyrics.lines).await?;
        Some(Lyrics { lines, source: lyrics.source.clone() })
    }

    async fn lyrics_as_they_come(&self, item: &Item) -> Lyrics {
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
        let id = librespot_core::SpotifyId::from_base62(track_id).ok()?;
        let session = tokio::time::timeout(PATIENCE, self.connection()).await.ok()?.ok()?;
        let bytes = session.spclient().get_lyrics(&id).await.ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// What the people you follow are listening to, newest first. Spotify's
    /// own (unofficial) friend feed, read with the playback session, so it
    /// needs playback set up here.
    pub async fn friend_activity(&self) -> Result<Vec<crate::friends::Friend>> {
        crate::friends::fetch(&self.connection().await?).await
    }

    /// An artist's popular songs. The built-in player's connection knows them,
    /// as Spotify's own apps do. Without it, or if it takes long, the Web API's
    /// search finds songs that name the artist.
    pub async fn popular_songs(&self, artist: &str, name: &str) -> crate::web::ApiResult<Vec<Item>> {
        let ask = async {
            let session = self.connection().await?;
            crate::details::popular(&session, artist).await
        };
        match tokio::time::timeout(PATIENCE, ask).await {
            Ok(Ok(songs)) if !songs.is_empty() => return Ok(songs),
            Ok(Ok(_)) => log::debug!("no popular songs over the player's connection"),
            Ok(Err(e)) => log::info!("popular songs over the player's connection: {e:#}"),
            Err(_) => log::info!("popular songs over the player's connection took too long"),
        }
        let found = self.web.artist_top_tracks(artist, Some(name)).await?;
        Ok(found.iter().filter_map(|track| crate::web::to_item(track, None)).collect())
    }

    /// What an artist released and appears on. The player's connection tells it
    /// in a few answers, or else Spotify's own artist page has the newest. The
    /// Web API takes an answer for every ten, and soon has enough of being
    /// asked: it's for when those fail, or take long.
    pub async fn releases(&self, artist: &str) -> crate::web::ApiResult<Vec<serde_json::Value>> {
        let over_player = async {
            let ask = async {
                let session = self.connection().await?;
                match crate::details::releases(&session, artist).await {
                    Ok(found) if !found.is_empty() => return Ok(found),
                    Ok(_) => log::info!("no releases over the player's connection"),
                    Err(e) => log::info!("releases over the player's connection: {e:#}"),
                }
                let found = crate::details::overview(&session, &self.http, artist).await?;
                ensure!(!found.is_empty(), "nothing on Spotify's artist page");
                Ok(found)
            };
            tokio::time::timeout(PATIENCE * 2, ask).await.unwrap_or_else(|_| Err(anyhow!("it took too long")))
        };
        first_with_something(over_player, HEAD_START, self.web.artist_albums(artist)).await
    }

    /// What Spotify has on its own Home for the account.
    pub async fn home(&self) -> Result<crate::home::Shelves> {
        let ask = async {
            let session = self.connection().await?;
            let token = self.web_grant.token().await?;
            crate::home::shelves(&session, &self.http, &token).await
        };
        tokio::time::timeout(PATIENCE * 2, ask).await.unwrap_or_else(|_| Err(anyhow!("it took too long")))
    }

    /// A playlist and its songs. The Web API has those that are yours; others',
    /// and Spotify's own, come over the player's connection.
    pub async fn playlist(&self, id: &str) -> crate::web::ApiResult<(serde_json::Value, Vec<serde_json::Value>)> {
        let over_player = || async {
            let ask = async { crate::home::playlist(&self.connection().await?, id).await };
            let found = tokio::time::timeout(PATIENCE * 3, ask).await.unwrap_or_else(|_| Err(anyhow!("it took too long")));
            found.inspect_err(|e| log::info!("a playlist over the player's connection: {e:#}")).ok()
        };
        // What Spotify makes itself: the Web API has none of them.
        let spotifys = id.starts_with("37i9");
        if spotifys {
            if let Some(found) = over_player().await {
                return Ok(found);
            }
        }
        let (info, items) = tokio::join!(self.web.playlist(id), self.web.playlist_items(id, 10_000));
        match (info, items) {
            (Ok(info), Ok(items)) if !items.is_empty() || spotifys => Ok((info, items)),
            (info, items) => match over_player().await.filter(|_| !spotifys) {
                // The Web API knows more about the list itself.
                Some((told, songs)) => Ok((info.unwrap_or(told), songs)),
                None => Ok((info?, items?)),
            },
        }
    }

    /// Songs that would go well with a playlist that has the songs `had`, in
    /// its order. `seen`: the ones suggested before.
    pub async fn suggested(&self, playlist: &str, had: &[String], seen: &[String]) -> Result<Vec<Item>> {
        let newest: Vec<String> = had.iter().rev().filter(|uri| uri.starts_with("spotify:track:")).take(crate::similar::RECENT).cloned().collect();
        let known = had.iter().chain(seen).cloned().collect();
        let ask = async { crate::similar::suggested(&self.connection().await?, playlist, &known, &newest).await };
        tokio::time::timeout(PATIENCE * 2, ask).await.unwrap_or_else(|_| Err(anyhow!("it took too long")))
    }

    /// The folders the account's playlists are in.
    pub async fn folders(&self) -> Result<Vec<crate::folders::Mark>> {
        let ask = async { crate::folders::all(&self.connection().await?).await };
        tokio::time::timeout(PATIENCE * 2, ask).await.unwrap_or_else(|_| Err(anyhow!("it took too long")))
    }

    /// Songs to go on with after `last`, for Soloist, whose list ends there.
    pub async fn similar(&self, context: Option<&str>, last: &str, had: &[String]) -> Result<Vec<Item>> {
        let known = had.iter().cloned().chain([last.to_string()]).collect();
        let ask = async { crate::similar::after(&self.connection().await?, context, &[last.to_string()], &known).await };
        tokio::time::timeout(PATIENCE * 2, ask).await.unwrap_or_else(|_| Err(anyhow!("it took too long")))
    }

    /// These songs with their names and covers, as many as can be found.
    pub async fn songs(&self, uris: &[String]) -> Vec<Item> {
        let ask = async {
            let session = self.connection().await?;
            crate::details::songs(&session, uris).await
        };
        match tokio::time::timeout(PATIENCE, ask).await {
            Ok(Ok(songs)) => return songs,
            Ok(Err(e)) => log::info!("songs over the player's connection: {e:#}"),
            Err(_) => log::info!("songs over the player's connection took too long"),
        }
        // The Web API has them one by one only: the next few will do.
        let mut found = Vec::new();
        for uri in uris.iter().filter(|uri| uri.starts_with("spotify:track:")).take(15) {
            match self.web.track(crate::web::id_of(uri)).await {
                Ok(track) => found.extend(crate::web::to_item(&track, None).map(|item| Item { uri: uri.clone(), ..item })),
                Err(e) => {
                    log::debug!("looking up a song: {e}");
                    break;
                }
            }
        }
        found
    }

    /// Applies equalizer settings straight away and saves them.
    pub fn set_equalizer(&self, equalizer: EqSettings) -> Result<EqSettings> {
        let equalizer = equalizer.sanitized();
        self.eq.set(equalizer.clone());
        self.keep_equalizer()?;
        Ok(equalizer)
    }

    /// Saves the equalizer of the device that plays, after `Event::PlaysOn`
    /// too, and returns it.
    pub fn keep_equalizer(&self) -> Result<EqSettings> {
        let (now, devices) = (self.eq.get(), self.eq.devices());
        let kept = self.settings.lock();
        if (&kept.equalizer, &kept.equalizers) != (&now, &devices) {
            drop(kept);
            self.update_settings(|s| (s.equalizer, s.equalizers) = (now.clone(), devices))?;
        }
        Ok(now)
    }

    // --- Secrets and Soloist -------------------------------------------------

    /// Starts Spotify Soloist, anew if it runs. What becomes of it comes as `Event::Soloist`.
    pub async fn soloist_start(&self, run: u64) {
        // Whoever played for it stops. One that's only joined goes on.
        self.jam_end().await;
        let mut start = {
            let s = self.settings.lock();
            let speakers = s.speakers.as_ref().map(|s| s.id.clone()).filter(|_| soloist::chooses_speakers());
            soloist::Start { run, device_name: s.soloist_device_name.clone(), volume: s.volume, speakers, wishes: soloist::Wishes { quality: s.soloist_quality, normalise: s.soloist_normalisation } }
        };
        // Ones that aren't plugged in now would leave it silent.
        if let Some(id) = start.speakers.take() {
            let there = tokio::task::spawn_blocking(speakers::list).await.unwrap_or_default();
            start.speakers = there.into_iter().map(|s| s.id).find(|there| *there == id);
        }
        self.soloist.start(start).await;
    }

    /// Stops it and forgets its sign-in, so that it can be paired anew.
    pub async fn soloist_forget(&self) {
        self.soloist.forget().await;
    }

    pub async fn soloist_stop(&self) {
        let jam = self.jam().filter(|jam| jam.about().soloist);
        if let Some(jam) = jam {
            jam.leave().await;
        }
        self.soloist.stop().await;
    }

    /// Asks Soloist itself for `action`. `playing`: whether it plays now.
    pub async fn soloist_transport(&self, action: Transport, playing: bool) -> Result<()> {
        if let Transport::Volume(v) = action {
            self.update_settings_soon(|s| s.volume = v.clamp(0.0, 1.0)); // for its next start
        }
        self.soloist.transport(action, playing).await
    }

    /// Changes what Soloist, the account's device `player`, has next. `uri`:
    /// the song it is about. Either way Soloist is asked again, so that what
    /// it really has is shown.
    pub async fn soloist_queue_edit(&self, player: &str, edit: crate::reorder::Edit, uri: Option<&str>) -> Result<()> {
        // One after the other: each starts from what the one before made.
        let _turn = self.editing.lock().await;
        let ask = async {
            let session = self.connection().await?;
            crate::reorder::edit(&session, player, edit, uri).await
        };
        let done = tokio::time::timeout(PATIENCE * 2, ask).await.unwrap_or_else(|_| Err(anyhow!("it took too long")));
        if done.is_ok() {
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        let _ = self.soloist.ask_queue().await;
        done
    }

    pub async fn soloist_queue_add(&self, uris: &[String]) -> Result<()> {
        self.soloist.queue_add(uris).await
    }

    /// Has Soloist play the `n`th of the songs to come.
    pub async fn soloist_skip(&self, n: usize) -> Result<()> {
        self.soloist.skip(n).await
    }

    /// Has Soloist say again what it plays.
    pub async fn soloist_say_again(&self) -> Result<()> {
        self.soloist.say_again().await
    }

    /// Which Soloist runs, or ran last.
    pub fn soloist_about(&self) -> Option<soloist::About> {
        self.soloist.about()
    }

    /// What the built-in player really plays. None while it isn't there.
    pub fn stream(&self) -> Option<crate::engine::Stream> {
        self.engine.try_lock().ok()?.as_ref().map(|engine| engine.stream())
    }

    /// What Soloist's own log said last of how good it plays.
    pub fn soloist_words(&self) -> Vec<String> {
        self.soloist.words()
    }

    /// Whether the visualisers get what Soloist plays.
    pub fn hears_soloist(&self) -> bool {
        self.soloist.audible()
    }

    /// Chooses the speakers to play on; `None` for the computer's default
    /// ones. Soloist takes them up from its next start on.
    pub async fn set_speakers(&self, speakers: Option<Speakers>) -> Result<()> {
        self.update_settings(|s| s.speakers = speakers.clone())?;
        if let Some(engine) = self.engine.lock().await.as_ref() {
            engine.set_device(speakers.map(|s| s.id));
        }
        Ok(())
    }

    // --- Housekeeping --------------------------------------------------------

    /// Saves the waveform being recorded and stops Soloist. Call on exit.
    pub fn shutdown(&self) {
        self.save_now();
        if let Some(jam) = self.jam() {
            jam.close();
        }
        if let Some(host) = self.host.lock().take() {
            host.close();
        }
        self.analyzer.flush();
        self.soloist.close();
        if let Some(session) = self.asking.try_lock().ok().and_then(|mut slot| slot.take()) {
            session.shutdown();
        }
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

    #[tokio::test]
    async fn an_artists_releases_come_from_whoever_has_them_first() {
        use crate::web::ApiError;
        let short = Duration::from_millis(5);
        let busy = || async { Err::<Vec<u8>, _>(ApiError { status: 429, message: "busy".into() }) };
        // At once, and the other isn't asked.
        assert_eq!(first_with_something(async { Ok(vec![1]) }, short, async { unreachable!() }).await.unwrap(), [1]);
        assert_eq!(first_with_something(async { bail!("no") }, short, async { Ok(vec![2]) }).await.unwrap(), [2]);
        // Too slow, but the only one with an answer.
        let slow = async { tokio::time::sleep(short * 6).await; Ok(vec![3]) };
        assert_eq!(first_with_something(slow, short, busy()).await.unwrap(), [3]);
        let never = async { std::future::pending::<()>().await; Ok(vec![]) };
        assert_eq!(first_with_something(never, short, async { Ok(vec![4]) }).await.unwrap(), [4]);
        assert_eq!(first_with_something(async { bail!("no") }, short, busy()).await.unwrap_err().message, "busy");
    }

    #[tokio::test]
    async fn without_a_sign_in_nothing_is_connected_to_ask() {
        let dir = std::env::temp_dir().join(format!("spotidwid-ask-{}", rand::random::<u32>()));
        let core = Core::new(dir.join("config"), dir.join("cache"), crate::events::ignore()).unwrap();
        core.update_settings(|s| s.engine = "soloist".into()).unwrap();
        if core.playback_grant.has_refresh_token() {
            return; // someone's own computer
        }
        // Says so at once, so that the Web API is asked instead.
        assert!(core.connection().await.err().unwrap().to_string().contains("authorized"));
        assert!(core.asking.lock().await.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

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
    fn many_changes_are_saved_together_a_moment_later() {
        let dir = std::env::temp_dir().join(format!("spotidwid-test-{}", rand::random::<u32>()));
        let core = Core::new(dir.join("config"), dir.join("cache"), crate::events::ignore()).unwrap();
        let saved = || Settings::load(&dir.join("config")).volume;
        let before = saved();
        for i in 1..=20 {
            core.update_settings_soon(|s| s.volume = f64::from(i) / 40.0);
        }
        assert_eq!((core.settings().volume, saved()), (0.5, before), "known at once, not on the disk yet");
        let start = std::time::Instant::now();
        while saved() != 0.5 {
            assert!(start.elapsed() < Duration::from_secs(20), "never saved");
            std::thread::sleep(Duration::from_millis(20));
        }
        // Closing the app doesn't wait for its turn.
        core.update_settings_soon(|s| s.volume = 0.3);
        core.shutdown();
        assert_eq!(saved(), 0.3);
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
        assert_eq!(core.settings().volume, 0.4);
        core.save_now();
        assert_eq!(Settings::load(&dir.join("config")).volume, 0.4);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_last_song_is_there_the_next_time() {
        let dir = std::env::temp_dir().join(format!("spotidwid-test-{}", rand::random::<u32>()));
        let open = || Core::new(dir.join("config"), dir.join("cache"), crate::events::ignore()).unwrap();
        let core = open();
        assert!(core.last_song().is_none());
        core.keep_song(None);
        assert!(core.last_song().is_none(), "no player, no song");
        let song = Item { uri: "spotify:track:a".into(), name: "A".into(), ..Item::default() };
        core.keep_song(Some(Kept::shown(song, &Snapshot::default(), 42_000)));
        let core = open();
        let state = core.player_state().await;
        assert_eq!((state.item.unwrap().name.as_str(), state.position_ms, state.playing), ("A", 42_000, false));
        assert_eq!(core.queue().await.current.unwrap().name, "A");
        // Damaged, it's as if there was none.
        std::fs::write(dir.join("config/last-song.json"), "{").unwrap();
        assert!(open().last_song().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
