//! Joins a Spotify Jam someone else started, and plays along with it. How one
//! is started here is in [`host`].
//!
//! Spotify has no public way in. Its own apps ask an internal service, over
//! the connection the built-in player has anyway: this app says that it's
//! there as one of the account's devices, joins with the link's token, and is
//! told from then on what the host plays, how far it is and what comes next.
//! The songs themselves come from Spotify as always; the built-in player is
//! only kept at the same place, or Spotify Soloist is (see [`steer`]). How that service works was found out by others
//! (see README), and it can change any day: it hasn't been tried with a real
//! Jam yet.
mod host;
mod speaker;
mod steer;

pub use host::{Dial, Host};
pub use steer::Remote;

use crate::engine::{Engine, PlayerState};
use crate::events::{Event, Events};
use crate::queue::{Item, Named, Repeat};
use crate::service::Transport;
use anyhow::{anyhow, bail, ensure, Context as _, Result};
use futures_util::StreamExt;
use librespot_core::dealer::manager::BoxedStreamResult;
use librespot_core::dealer::protocol::{Message as Pushed, PayloadValue};
use librespot_core::error::ErrorKind;
use librespot_core::Session;
use librespot_protocol::connect::{Cluster, ClusterUpdate};
use parking_lot::Mutex;
use protobuf::Message;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Off by less than this isn't worth a jump.
const NEAR: i64 = 1500;
/// Around the change of songs, one of the two may be this much ahead.
const CHANGE: i64 = 12_000;
/// How many songs to come are taken over: enough to see and to get ready.
const AHEAD: usize = 20;
/// Looked at again: just after a start, while it plays, and while it doesn't.
const SOON: Duration = Duration::from_secs(1);
const LATER: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_secs(30);
/// Waits before the connection is tried again.
const AGAIN: [u64; 5] = [1, 3, 8, 15, 30];

const ENDED: &str = "The Jam has ended";

// --- The link ----------------------------------------------------------------

/// What someone pasted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invite {
    Token(String),
    /// A short link, which leads to the real one.
    Short(String),
}

/// Whether that's an invitation to a Jam.
pub fn invite(text: &str) -> Option<Invite> {
    let text = text.trim();
    if let Some(token) = token(text) {
        return Some(Invite::Token(token));
    }
    let url = reqwest::Url::parse(text).or_else(|_| reqwest::Url::parse(&format!("https://{text}"))).ok()?;
    (matches!(url.host_str(), Some("spotify.link" | "spotify.app.link")) && url.path().len() > 1).then(|| Invite::Short(url.to_string()))
}

/// The Jam's token, wherever it is in there.
fn token(text: &str) -> Option<String> {
    let (_, rest) = text.split_once("socialsession")?;
    let rest = rest.strip_prefix('/').or_else(|| rest.strip_prefix(':')).or_else(|| rest.strip_prefix("%2F")).or_else(|| rest.strip_prefix("%3A"))?;
    let token: String = rest.chars().take_while(char::is_ascii_alphanumeric).collect();
    (token.len() >= 8).then_some(token)
}

fn trusted(url: &reqwest::Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    url.scheme() == "https" && (matches!(host, "spotify.link" | "spotify.app.link" | "spotify.com") || host.ends_with(".spotify.com"))
}

/// Follows a short link to the Jam's token, on Spotify's own pages only.
async fn resolve(link: &str, trusted: impl Fn(&reqwest::Url) -> bool) -> Result<String> {
    const LOST: &str = "That link doesn't lead to a Jam";
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(10)).build()?;
    let mut url = reqwest::Url::parse(link)?;
    for _ in 0..6 {
        ensure!(trusted(&url), LOST);
        let mut answer = http.get(url.clone()).send().await.context("Couldn't open the link")?;
        if let Some(to) = answer.headers().get("location").and_then(|to| to.to_str().ok()) {
            if let Some(token) = token(to) {
                return Ok(token);
            }
            url = url.join(to)?;
            continue;
        }
        // The page itself has it, near its top.
        let mut page = Vec::new();
        while let Some(more) = answer.chunk().await? {
            page.extend_from_slice(&more);
            if page.len() > 256 * 1024 {
                break;
            }
        }
        return token(&String::from_utf8_lossy(&page)).context(LOST);
    }
    bail!(LOST)
}

// --- What Spotify says ---------------------------------------------------------

/// A Jam, as the app shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    /// Who started it. Empty: Spotify didn't say.
    pub host: String,
    /// Everybody in it, the host too.
    pub members: Vec<String>,
    /// Paused here while it goes on elsewhere.
    pub paused_here: bool,
    /// Nothing plays in it right now.
    pub silent: bool,
    /// This account started it, here.
    pub own: bool,
    /// What others join it with. Empty: Spotify didn't say.
    pub link: String,
    /// Somebody else's, and Spotify Soloist is what plays it here.
    pub soloist: bool,
    /// The player here can't play the song that's on.
    pub stuck: bool,
}

fn link_to(token: &str) -> String {
    if token.is_empty() { String::new() } else { format!("https://open.spotify.com/socialsession/{token}") }
}

/// Its id, and who is in it.
fn info(v: &Value) -> (Option<String>, About) {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let empty = Vec::new();
    let members = v["session_members"].as_array().unwrap_or(&empty);
    let named = |m: &Value| Some(text(&m["display_name"])).filter(|n| !n.is_empty()).unwrap_or_else(|| text(&m["username"]));
    let owner = v["session_owner_id"].as_str().filter(|id| !id.is_empty());
    let host = members.iter().find(|m| owner.is_some() && m["id"].as_str() == owner).map(named).unwrap_or_default();
    let members = members.iter().map(named).filter(|n| !n.is_empty()).collect();
    let link = v["join_session_token"].as_str().map(link_to).unwrap_or_default();
    (v["session_id"].as_str().filter(|id| !id.is_empty()).map(Into::into), About { host, members, link, ..About::default() })
}

/// What a word about the Jam means.
#[derive(Debug, PartialEq)]
enum Word {
    Over(&'static str),
    /// Somebody came or went.
    People(About),
    Nothing,
}

fn word(v: &Value) -> Word {
    let why = find(v, "reason");
    // Its number, if it isn't said by name.
    match (why.and_then(Value::as_str), why.and_then(Value::as_u64)) {
        (Some("SESSION_DELETED"), _) | (_, Some(4)) => return Word::Over(ENDED),
        (Some("YOU_LEFT"), _) | (_, Some(5)) => return Word::Over("You left the Jam"),
        (Some("YOU_WERE_KICKED"), _) | (_, Some(6)) => return Word::Over("The host took you out of the Jam"),
        (Some("YOU_WERE_REMOVED_UNSUPPORTED_CONTENT"), _) => return Word::Over("The Jam plays something that can't be shared"),
        _ => {}
    }
    match find(v, "session_members").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => find(v, "session").map_or(Word::Nothing, |session| Word::People(info(session).1)),
        _ => Word::Nothing,
    }
}

/// The value called `key`, however deep it is.
fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|v| find(v, key))),
        Value::Array(list) => list.iter().find_map(|v| find(v, key)),
        _ => None,
    }
}

fn payload(news: &Pushed) -> Value {
    match &news.payload {
        PayloadValue::Raw(bytes) => serde_json::from_slice(bytes).unwrap_or_default(),
        PayloadValue::Json(text) => serde_json::from_str(text).unwrap_or_default(),
        PayloadValue::Empty => Value::Null,
    }
}

fn cluster(news: Pushed) -> Result<Cluster> {
    let update = match news.payload {
        PayloadValue::Raw(bytes) => ClusterUpdate::parse_from_bytes(&bytes)?,
        _ => match Pushed::try_from_json::<ClusterUpdate>(news)? {
            librespot_core::dealer::protocol::FallbackWrapper::Inner(update) => update,
            _ => bail!("not what plays"),
        },
    };
    update.cluster.into_option().context("it says nothing")
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as i64)
}

/// What the Jam plays.
#[derive(Debug, Clone, Default, PartialEq)]
struct Playing {
    uri: String,
    /// What Spotify calls it, if it said so along with it.
    title: String,
    playing: bool,
    /// When the song would have begun, by this computer's clock, if it
    /// had played since then. While paused: where it is.
    began: i64,
    position: i64,
    duration: i64,
    next: Vec<String>,
    /// The device to tell what to do.
    device: String,
}

impl Playing {
    /// `ahead`: how much this computer's clock is ahead of Spotify's.
    fn new(cluster: &Cluster, ahead: i64) -> Self {
        let state = cluster.player_state.clone().unwrap_or_default();
        let track = state.track.clone().unwrap_or_default();
        let song = |uri: &str| matches!(crate::web::kind_of(uri), "track" | "episode");
        Self {
            title: track.metadata.get("title").cloned().unwrap_or_default(),
            playing: state.is_playing && !state.is_paused && song(&track.uri),
            began: state.timestamp + ahead - state.position_as_of_timestamp,
            position: state.position_as_of_timestamp,
            duration: state.duration,
            next: state.next_tracks.iter().map(|t| t.uri.clone()).filter(|uri| song(uri)).take(AHEAD).collect(),
            device: cluster.active_device_id.clone(),
            uri: if song(&track.uri) { track.uri } else { String::new() },
        }
    }

    fn at(&self, now: i64) -> i64 {
        if self.playing { (now - self.began).max(self.position) } else { self.position }
    }
}

// --- Keeping up ----------------------------------------------------------------

/// What the built-in player has to do to be where the Jam is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Stay,
    Pause,
    /// Another song.
    Start(i64),
    /// The same song at another place.
    Seek(i64),
}

/// `here`: whether it should be heard here too.
fn step(jam: &Playing, own: &PlayerState, here: bool, now: i64) -> Step {
    let uri = own.item.as_ref().map(|i| i.uri.as_str()).unwrap_or_default();
    if jam.uri.is_empty() || !here {
        return if own.playing { Step::Pause } else { Step::Stay };
    }
    let at = jam.at(now);
    let left = jam.duration - at;
    let own_at = i64::from(own.position_ms) - i64::from(own.lead_ms);
    if uri != jam.uri {
        // This one is through a little sooner, or the Jam's next one just began.
        let sooner = own.playing && jam.playing && jam.next.first().is_some_and(|next| next == uri) && left < CHANGE;
        let own_left = own.item.as_ref().map_or(0, |i| i64::from(i.duration_ms)) - own_at;
        let ending = own.playing && jam.playing && !uri.is_empty() && at < NEAR && own_left < NEAR;
        return if sooner || ending { Step::Stay } else { Step::Start(at) };
    }
    if !jam.playing {
        return if own.playing { Step::Pause } else { Step::Stay };
    }
    // The next one is about to be told.
    if jam.duration > 0 && left < NEAR {
        return Step::Stay;
    }
    if !own.playing || !own.buffering && (own_at - at).abs() > NEAR {
        return Step::Seek(at);
    }
    Step::Stay
}

/// What plays a Jam here.
pub enum Player {
    BuiltIn(Arc<Engine>),
    Soloist(Remote),
}

/// A Jam that has been joined.
pub struct Jam {
    player: Player,
    /// How the built-in player was before.
    before: Option<(bool, Repeat)>,
    steer: tokio::sync::Mutex<steer::Steer>,
    dial: Dial,
    events: Events,
    session: Mutex<Session>,
    /// This app's name among the account's devices, for as long as it's in.
    me: String,
    /// The device that joined: this app, or Soloist.
    joined: Mutex<String>,
    token: String,
    id: String,
    about: Mutex<About>,
    /// The device that plays for everybody.
    device: Mutex<String>,
    /// It should be heard here.
    here: AtomicBool,
    over: AtomicBool,
    wake: tokio::sync::Notify,
    runtime: tokio::runtime::Handle,
}

/// The lines news of a Jam comes over.
struct Lines {
    plays: BoxedStreamResult<Pushed>,
    words: BoxedStreamResult<Pushed>,
}

fn lines(session: &Session) -> Result<Lines> {
    let line = |name: &str| session.dealer().listen_for(name, Ok);
    let words = futures_util::stream::select(line("hm://social-connect/v2/session_update")?, line("social-connect/v2/session_update")?);
    Ok(Lines { plays: line("hm://connect-state/v1/cluster")?, words: Box::pin(words) })
}

/// Joins the Jam `text` invites to.
pub async fn join(player: Player, dial: Dial, events: Events, text: &str) -> Result<Arc<Jam>> {
    let token = match invite(text).context("That isn't a link to a Jam")? {
        Invite::Token(token) => token,
        Invite::Short(link) => resolve(&link, trusted).await?,
    };
    let session = dial().await?;
    let answer = session.spclient().request_as_json(&Method::GET, &format!("/social-connect/v2/sessions/info/{token}"), None, None).await.map_err(refused)?;
    let (id, mut about) = info(&serde_json::from_slice(&answer).unwrap_or_default());
    let id = id.context("That Jam has ended, or its link doesn't work any more")?;
    about.link = link_to(&token);
    let me = format!("hobs_{}", session.device_id());
    let (lines, first, joined) = enter(&session, &me, &token, player.device()).await?;
    let before = match &player {
        Player::BuiltIn(engine) => {
            let mut queue = engine.queue.lock();
            let before = (queue.shuffle, queue.repeat);
            queue.set_shuffle(false);
            queue.repeat = Repeat::Off;
            Some(before)
        }
        Player::Soloist(_) => {
            about.soloist = true;
            None
        }
    };
    let jam = Arc::new(Jam {
        player,
        before,
        steer: Default::default(),
        dial,
        events,
        session: Mutex::new(session),
        me,
        joined: Mutex::new(joined),
        token,
        id,
        about: Mutex::new(about),
        device: Default::default(),
        here: AtomicBool::new(true),
        over: AtomicBool::new(false),
        wake: Default::default(),
        runtime: tokio::runtime::Handle::current(),
    });
    log::info!("joined a Jam");
    tokio::spawn(jam.clone().follow(lines, first));
    Ok(jam)
}

fn refused(e: librespot_core::Error) -> anyhow::Error {
    log::info!("Spotify about a Jam: {e}");
    match e.kind {
        ErrorKind::NotFound => anyhow!("That Jam has ended, or its link doesn't work any more"),
        ErrorKind::PermissionDenied | ErrorKind::Unauthenticated => anyhow!("Spotify doesn't let this account join that Jam"),
        ErrorKind::ResourceExhausted => anyhow!("Spotify is busy. Try again in a moment."),
        _ => anyhow!("Couldn't join the Jam: {e}"),
    }
}

/// Says that this app is there, then joins. `player`: the device that is to
/// play, if that isn't this app. Returns what plays, if it's known, and which
/// device was taken.
async fn enter(session: &Session, me: &str, token: &str, player: Option<&str>) -> Result<(Lines, Option<Cluster>, String)> {
    let lines = lines(session)?;
    crate::reorder::listen(session).await?;
    announce(session, me).await?;
    let attempt = format!("{:032x}", rand::random::<u128>());
    let mut joined = Err(anyhow!("Couldn't join the Jam"));
    'joining: for device in player.into_iter().chain([me]) {
        for control in ["control", "listen_and_control"] {
            let ask = format!("/social-connect/v2/sessions/join/{token}?playback_control={control}&join_type=deeplinking&local_device_id={device}&join_attempt_id={attempt}");
            match session.spclient().request_as_json(&Method::POST, &ask, None, None).await {
                Ok(_) => {
                    log::info!("the Jam took {}", if device == me { "this app" } else { "Soloist" });
                    joined = Ok(device.to_string());
                    break 'joining;
                }
                Err(e) => joined = Err(refused(e)),
            }
        }
    }
    let joined = match joined {
        Ok(joined) => joined,
        Err(e) => {
            leave_devices(session, me).await;
            return Err(e);
        }
    };
    // Only changes are told from now on. Being there again tells how it is.
    let first = announce(session, me).await.inspect_err(|e| log::debug!("what the Jam plays: {e:#}")).ok();
    Ok((lines, first, joined))
}

async fn announce(session: &Session, me: &str) -> Result<Cluster> {
    let mut headers = HeaderMap::new();
    headers.insert("x-spotify-connection-id", session.connection_id().parse()?);
    let answer = session.spclient().request_with_protobuf(&Method::PUT, &format!("/connect-state/v1/devices/{me}"), Some(headers), &crate::reorder::hello(me)).await?;
    Ok(Cluster::parse_from_bytes(&answer)?)
}

async fn leave_devices(session: &Session, me: &str) {
    if let Err(e) = session.spclient().request(&Method::DELETE, &format!("/connect-state/v1/devices/{me}"), None, None).await {
        log::debug!("couldn't leave the account's devices: {e}");
    }
}

/// How the following of one connection ended.
enum End {
    Over(&'static str),
    /// The connection is gone.
    Lost,
}

impl Player {
    /// The Connect device it is.
    fn device(&self) -> Option<&str> {
        match self {
            Player::BuiltIn(_) => None,
            Player::Soloist(remote) => Some(&remote.id),
        }
    }

    async fn pause(&self) {
        match self {
            Player::BuiltIn(engine) => engine.pause(),
            Player::Soloist(remote) => remote.act(steer::Act::Do(Transport::Pause)).await,
        }
    }

    fn broken(&self) -> bool {
        matches!(self, Player::BuiltIn(engine) if engine.is_broken())
    }
}

impl Jam {
    /// Whether it's heard here.
    pub fn plays_here(&self) -> bool {
        match &self.player {
            Player::BuiltIn(engine) => engine.is_playing(),
            Player::Soloist(remote) => remote.state().is_some_and(|state| state.playing),
        }
    }

    /// Has the player say again how it is.
    pub async fn show(&self) {
        match &self.player {
            Player::BuiltIn(engine) => engine.emit_state(),
            Player::Soloist(remote) => drop(remote.soloist.say_again().await),
        }
    }

    pub fn about(&self) -> About {
        self.about.lock().clone()
    }

    /// Whether it still goes on.
    pub fn on(&self) -> bool {
        !self.over.load(Ordering::Acquire)
    }

    /// Changes what's shown of it, and tells the app if that's news.
    fn tell(&self, change: impl FnOnce(&mut About)) {
        let mut about = self.about.lock();
        let was = about.clone();
        change(&mut about);
        if *about != was && self.on() {
            (self.events)(Event::Jam(Some(about.clone())));
        }
    }

    /// Pauses it here only, or joins in again where it is by now.
    pub fn hear(&self, on: bool) {
        self.here.store(on, Ordering::Release);
        if let (Player::BuiltIn(engine), false) = (&self.player, on) {
            engine.pause();
        }
        self.tell(|about| about.paused_here = !on);
        self.wake.notify_one();
    }

    pub async fn next(&self) -> Result<()> {
        self.command(json!({ "endpoint": "skip_next" })).await
    }

    pub async fn previous(&self) -> Result<()> {
        self.command(json!({ "endpoint": "skip_prev" })).await
    }

    pub async fn seek(&self, ms: u32) -> Result<()> {
        self.command(json!({ "endpoint": "seek_to", "value": ms, "position": ms, "relative": "beginning" })).await
    }

    pub async fn add(&self, uris: &[String]) -> Result<()> {
        for uri in uris {
            self.command(json!({ "endpoint": "add_to_queue", "track": { "uri": uri, "metadata": { "is_queued": "true" }, "provider": "queue" } })).await?;
        }
        Ok(())
    }

    /// Asks the device that plays for everybody.
    async fn command(&self, mut command: Value) -> Result<()> {
        let device = self.device.lock().clone();
        ensure!(!device.is_empty(), "Nothing plays in the Jam right now");
        command["logging_params"] = json!({ "command_id": format!("{:032x}", rand::random::<u128>()) });
        let session = self.session.lock().clone();
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let to = format!("/connect-state/v1/player/command/from/{}/to/{device}", self.me);
        let body = json!({ "command": command }).to_string();
        session.spclient().request_as_json(&Method::POST, &to, Some(headers), Some(&body)).await.map_err(|e| {
            log::info!("asking the Jam: {e}");
            anyhow!("The Jam didn't take that. The host may have kept it to themselves.")
        })?;
        Ok(())
    }

    /// It's over for this app. False if it was already.
    fn finish(&self) -> bool {
        if self.over.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.wake.notify_one();
        if let (Player::BuiltIn(engine), Some((shuffle, repeat))) = (&self.player, self.before) {
            engine.set_shuffle(shuffle);
            engine.set_repeat(repeat);
        }
        true
    }

    /// Leaves it, and the music stops.
    pub async fn leave(&self) {
        if !self.finish() {
            return;
        }
        if let Player::BuiltIn(engine) = &self.player {
            engine.pause();
        }
        (self.events)(Event::Jam(None));
        self.say_goodbye().await;
        if let Player::Soloist(_) = &self.player {
            // Once out of it, so that the pause isn't taken for everybody's.
            self.player.pause().await;
            self.restore().await;
        }
    }

    /// Soloist's shuffle and repeat are the user's again.
    async fn restore(&self) {
        let acts = self.steer.lock().await.back();
        if let Player::Soloist(remote) = &self.player {
            for act in acts {
                remote.act(act).await;
            }
        }
    }

    /// Leaves it because something else is about to play. From here on it
    /// keeps its hands off the player; Spotify is told in the background.
    pub fn quit(self: Arc<Self>) {
        if self.finish() {
            (self.events)(Event::Jam(None));
            self.runtime.clone().spawn(async move { self.say_goodbye().await });
        }
    }

    async fn say_goodbye(&self) {
        let session = self.session.lock().clone();
        let to = format!("/social-connect/v3/sessions/{}/leave?local_device_id={}", self.id, self.joined.lock());
        if let Err(e) = session.spclient().request_as_json(&Method::POST, &to, None, None).await {
            log::info!("leaving the Jam: {e}");
        }
        leave_devices(&session, &self.me).await;
    }

    /// Leaves it as the app closes, which waits a moment for that at most.
    pub fn close(self: &Arc<Self>) {
        if !self.finish() {
            return;
        }
        let (done, wait) = std::sync::mpsc::channel();
        let jam = self.clone();
        self.runtime.spawn(async move {
            jam.say_goodbye().await;
            let _ = done.send(());
        });
        let _ = wait.recv_timeout(Duration::from_millis(700));
    }

    async fn follow(self: Arc<Self>, mut lines: Lines, mut first: Option<Cluster>) {
        let end = 'on: loop {
            match self.keep_up(lines, first.take()).await {
                End::Over(why) => break why,
                End::Lost => log::info!("the connection to the Jam is gone, joining again"),
            }
            let mut tries = AGAIN.iter();
            loop {
                let Some(wait) = tries.next() else { break 'on "The connection to the Jam was lost" };
                tokio::time::sleep(Duration::from_secs(*wait)).await;
                if !self.on() {
                    return;
                }
                let again = async {
                    let session = (self.dial)().await?;
                    let (lines, first, joined) = enter(&session, &self.me, &self.token, self.player.device()).await?;
                    (*self.session.lock(), *self.joined.lock()) = (session, joined);
                    anyhow::Ok((lines, first))
                };
                match again.await {
                    Ok((again, cluster)) => {
                        (lines, first) = (again, cluster);
                        break;
                    }
                    Err(e) => log::info!("joining the Jam again: {e:#}"),
                }
            }
        };
        if self.finish() {
            self.player.pause().await;
            self.restore().await;
            log::info!("the Jam: {end}");
            (self.events)(Event::JamOver(end));
            let session = self.session.lock().clone();
            leave_devices(&session, &self.me).await;
        }
    }

    async fn keep_up(&self, mut lines: Lines, first: Option<Cluster>) -> End {
        let session = self.session.lock().clone();
        let mut line = session.connection_id();
        let mut ahead = i64::MAX;
        let mut jam: Option<Playing> = None;
        let mut hold = Hold::default();
        let mut news = first;
        loop {
            if let Some(cluster) = news.take() {
                if cluster.server_timestamp_ms > 0 {
                    ahead = ahead.min(now_ms() - cluster.server_timestamp_ms);
                }
                let playing = Playing::new(&cluster, if ahead == i64::MAX { 0 } else { ahead });
                self.device.lock().clone_from(&playing.device);
                // Paused for oneself, Soloist says nothing about the others.
                if self.here.load(Ordering::Acquire) || self.player.device() != Some(&playing.device) {
                    self.tell(|about| about.silent = !playing.playing);
                }
                jam = Some(playing);
            }
            let restless = match (&self.player, &jam) {
                (Player::BuiltIn(engine), Some(jam)) => {
                    hold.bring(self, engine, &session, jam).await;
                    hold.settling
                }
                (Player::BuiltIn(_), None) => false,
                (Player::Soloist(remote), _) => self.steer(remote, jam.as_ref()).await,
            };
            let plays = jam.as_ref().is_some_and(|jam| jam.playing) && self.here.load(Ordering::Acquire);
            let wait = match (restless, plays) {
                (true, _) => SOON,
                (_, true) => LATER,
                _ => IDLE,
            };
            tokio::select! {
                plays = lines.plays.next() => match plays {
                    Some(Ok(pushed)) => news = cluster(pushed).inspect_err(|e| log::debug!("what the Jam plays: {e:#}")).ok(),
                    Some(Err(e)) => log::debug!("what the Jam plays: {e}"),
                    None => return End::Lost,
                },
                said = lines.words.next() => match said {
                    Some(Ok(pushed)) => match word(&payload(&pushed)) {
                        Word::Over(why) => return End::Over(why),
                        Word::People(people) => self.tell(|about| {
                            if !people.host.is_empty() {
                                about.host = people.host;
                            }
                            about.members = people.members;
                        }),
                        Word::Nothing => {}
                    },
                    Some(Err(e)) => log::debug!("a word about the Jam: {e}"),
                    None => return End::Lost,
                },
                () = self.wake.notified() => {}
                // Spotify, or its own window, may have it play or stop.
                () = self.moved() => {}
                () = tokio::time::sleep(wait) => {}
            }
            if !self.on() || self.player.broken() {
                return End::Over("The Jam stopped here, because the player did");
            }
            if session.is_invalid() {
                return End::Lost;
            }
            // Opened again, the line has another name, and nothing comes over it until that's told.
            let name = session.connection_id();
            if name != line {
                line = name;
                news = news.or(announce(&session, &self.me).await.inspect_err(|e| log::info!("back in the Jam: {e:#}")).ok());
            }
        }
    }

    /// Soloist does something else than at the last look.
    async fn moved(&self) {
        match &self.player {
            Player::BuiltIn(_) => std::future::pending().await,
            Player::Soloist(remote) => remote.soloist.moved().await,
        }
    }

    /// Takes Soloist to where the Jam is, if it isn't. True: look again soon.
    async fn steer(&self, remote: &Remote, jam: Option<&Playing>) -> bool {
        let here = self.here.load(Ordering::Acquire);
        // If it's the one that plays for this account, Spotify leads it.
        let theirs = jam.filter(|jam| jam.device != remote.id);
        let (look, restless) = {
            let mut steer = self.steer.lock().await;
            let look = steer.look(theirs, remote.state().as_ref(), here, Instant::now(), now_ms());
            (look, steer.restless())
        };
        if !self.on() {
            return false;
        }
        self.tell(|about| about.stuck = look.stuck);
        if look.gone {
            self.hear(false);
        }
        for act in look.acts {
            remote.act(act).await;
        }
        restless
    }
}

/// Holds the built-in player at the Jam's place.
#[derive(Default)]
struct Hold {
    songs: HashMap<String, Item>,
    /// The song it was started with last, and when that one had begun.
    started: Option<(String, i64)>,
    /// What was made to come next.
    next: Vec<String>,
    /// It takes this long from asking for a song until it plays.
    slow: i64,
    settling: bool,
}

impl Hold {
    async fn bring(&mut self, jam: &Jam, engine: &Engine, session: &Session, playing: &Playing) {
        let here = jam.here.load(Ordering::Acquire);
        let wanted: Vec<String> = std::iter::once(&playing.uri).chain(&playing.next).filter(|uri| !uri.is_empty() && !self.songs.contains_key(*uri)).cloned().collect();
        if here && !wanted.is_empty() {
            let known = tokio::time::timeout(Duration::from_secs(4), crate::details::songs(session, &wanted)).await;
            let known = known.unwrap_or_else(|_| Err(anyhow!("it took too long"))).inspect_err(|e| log::debug!("the Jam's songs: {e:#}")).unwrap_or_default();
            if self.songs.len() > 500 {
                self.songs.clear();
            }
            self.songs.extend(known.into_iter().map(|item| (item.uri.clone(), item)));
        }
        if !jam.on() {
            return;
        }
        let own = engine.state();
        let now = now_ms();
        let todo = step(playing, &own, jam.here.load(Ordering::Acquire), now);
        if self.settling && own.playing && !own.buffering {
            let late = playing.at(now) - (i64::from(own.position_ms) - i64::from(own.lead_ms));
            self.slow = (self.slow + late).clamp(0, 4000);
            self.settling = false;
        }
        let song = (playing.uri.clone(), playing.began);
        match todo {
            Step::Pause => engine.pause(),
            Step::Start(at) => {
                // It was tried, and the player went on without it: it can't play that here.
                if self.started.as_ref().is_some_and(|(uri, began)| *uri == song.0 && playing.playing && (began - song.1).abs() < 3000) {
                    engine.pause();
                    return;
                }
                let items = std::iter::once(self.item(&playing.uri, playing)).chain(playing.next.iter().map(|uri| self.item(uri, playing))).collect();
                let at = if playing.playing { at + self.slow } else { at };
                engine.play_along(items, name(&jam.about()), playing.playing, at.max(0) as u32);
                self.next.clone_from(&playing.next);
                self.started = Some(song);
                self.settling = playing.playing;
                return;
            }
            Step::Seek(at) => {
                engine.seek((at + self.slow).max(0) as u32);
                engine.play();
                self.settling = true;
            }
            Step::Stay => {}
        }
        let same = own.item.as_ref().is_some_and(|item| item.uri == playing.uri);
        if here && same && self.next != playing.next {
            let items = playing.next.iter().map(|uri| self.item(uri, playing)).collect();
            engine.queue.lock().follow(items);
            engine.emit_queue();
            self.next.clone_from(&playing.next);
        }
    }

    fn item(&self, uri: &str, playing: &Playing) -> Item {
        self.songs.get(uri).cloned().unwrap_or_else(|| {
            let current = uri == playing.uri;
            let name = if current && !playing.title.is_empty() { playing.title.clone() } else { "A song from the Jam".into() };
            Item { uri: uri.into(), name, artists: Vec::<Named>::new(), duration_ms: if current { playing.duration.max(0) as u32 } else { 0 }, ..Item::default() }
        })
    }
}

fn name(about: &About) -> String {
    if about.host.is_empty() { "A Jam".into() } else { format!("{}'s Jam", about.host) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use librespot_protocol::player::{PlayerState as Theirs, ProvidedTrack};
    use protobuf::MessageField;

    const TOKEN: &str = "6sGmYyqTAQzeyFVbdBDTyB";

    #[test]
    fn links_to_a_jam_are_known_by_their_token() {
        for link in [
            "https://open.spotify.com/socialsession/6sGmYyqTAQzeyFVbdBDTyB?si=1",
            " open.spotify.com/socialsession/6sGmYyqTAQzeyFVbdBDTyB ",
            "spotify:socialsession:6sGmYyqTAQzeyFVbdBDTyB",
            "https://x.spotify.com/?to=https%3A%2F%2Fopen.spotify.com%2Fsocialsession%2F6sGmYyqTAQzeyFVbdBDTyB%3Fsi",
        ] {
            assert_eq!(invite(link), Some(Invite::Token(TOKEN.into())), "{link}");
        }
        assert_eq!(invite("https://spotify.link/AbC"), Some(Invite::Short("https://spotify.link/AbC".into())));
        assert_eq!(invite("spotify.link/AbC"), Some(Invite::Short("https://spotify.link/AbC".into())));
        for other in ["https://open.spotify.com/track/6sGmYyqTAQzeyFVbdBDTyB", "spotify.link", "https://evil.link/x", "jam", "", "socialsession"] {
            assert_eq!(invite(other), None, "{other}");
        }
    }

    #[test]
    fn short_links_are_followed_on_spotifys_own_pages_only() {
        let good = |url: &str| trusted(&reqwest::Url::parse(url).unwrap());
        assert!(good("https://spotify.link/a") && good("https://open.spotify.com/b"));
        assert!(!good("http://spotify.link/a") && !good("https://notspotify.com/") && !good("https://spotify.com.evil.org/"));
    }

    /// Answers each request in turn.
    async fn pages(answers: Vec<String>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/start", server.local_addr().unwrap());
        tokio::spawn(async move {
            for answer in answers {
                let (mut to, _) = server.accept().await.unwrap();
                let _ = to.read(&mut [0; 4096]).await;
                to.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        url
    }

    #[tokio::test]
    async fn a_short_link_leads_to_the_token() {
        let moved = |to: &str| format!("HTTP/1.1 302 Found\r\nlocation: {to}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        let page = |text: &str| format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len());
        let here = |url: &reqwest::Url| url.host_str() == Some("127.0.0.1");
        let straight = pages(vec![moved("/on"), moved(&format!("https://open.spotify.com/socialsession/{TOKEN}"))]).await;
        assert_eq!(resolve(&straight, here).await.unwrap(), TOKEN);
        let inside = pages(vec![page(&format!("<a href=\"spotify:socialsession:{TOKEN}\">"))]).await;
        assert_eq!(resolve(&inside, here).await.unwrap(), TOKEN);
        let nothing = pages(vec![page("a song")]).await;
        assert!(resolve(&nothing, here).await.is_err());
        let away = pages(vec![moved("http://localhost:1/")]).await;
        assert!(resolve(&away, here).await.unwrap_err().to_string().contains("doesn't lead"));
    }

    #[test]
    fn who_is_in_it_and_how_it_ends() {
        let session = json!({ "session_id": "s1", "session_owner_id": "u1", "session_members": [
            { "id": "u2", "display_name": "Bo" }, { "id": "u1", "display_name": "Ada" }, { "id": "u3", "username": "cy" }] });
        let (id, about) = info(&session);
        assert_eq!((id.as_deref(), about.host.as_str(), about.members.join(" ")), (Some("s1"), "Ada", "Bo Ada cy".into()));
        assert_eq!(info(&json!({})), (None, About::default()));

        assert_eq!(word(&json!({ "session": session, "reason": "USER_JOINED" })), Word::People(about));
        assert_eq!(word(&json!([{ "deep": { "reason": "SESSION_DELETED" } }])), Word::Over(ENDED));
        assert_eq!(word(&json!({ "reason": 6 })), word(&json!({ "reason": "YOU_WERE_KICKED" })));
        assert_eq!(word(&Value::Null), Word::Nothing);
    }

    fn says(uri: &str, position: i64, playing: bool) -> Cluster {
        let track = |uri: &str| ProvidedTrack { uri: uri.into(), ..Default::default() };
        let state = Theirs {
            timestamp: 100_000,
            position_as_of_timestamp: position,
            duration: 200_000,
            is_playing: true,
            is_paused: !playing,
            track: MessageField::some(track(uri)),
            next_tracks: vec![track("spotify:track:b"), track("spotify:delimiter"), track("spotify:track:c")],
            ..Default::default()
        };
        Cluster { active_device_id: "host".into(), player_state: MessageField::some(state), ..Default::default() }
    }

    fn own(uri: &str, position_ms: u32, playing: bool) -> PlayerState {
        let item = Item { uri: uri.into(), duration_ms: 200_000, ..Item::default() };
        PlayerState { playing, position_ms, item: (!uri.is_empty()).then_some(item), ..PlayerState::default() }
    }

    const A: &str = "spotify:track:a";
    const B: &str = "spotify:track:b";

    #[test]
    fn a_push_says_where_the_jam_is() {
        // It comes over the line packed up, or as it is on the way back.
        let update = ClusterUpdate { cluster: MessageField::some(says(A, 5000, true)), ..Default::default() };
        let news = Pushed { headers: HashMap::new(), uri: String::new(), payload: PayloadValue::Raw(update.write_to_bytes().unwrap()) };
        // This computer's clock is 40 s ahead.
        let jam = Playing::new(&cluster(news).unwrap(), 40_000);
        assert_eq!((jam.uri.as_str(), jam.device.as_str(), jam.next.len()), (A, "host", 2));
        assert_eq!(jam.at(143_000), 8000);
        assert_eq!(Playing::new(&says(A, 5000, false), 0).at(500_000), 5000, "it stands still while it's paused");
        assert!(Playing::new(&Cluster::default(), 0).uri.is_empty());
    }

    #[test]
    fn the_player_is_brought_to_where_the_jam_is() {
        let jam = Playing::new(&says(A, 5000, true), 0);
        let at = |own: &PlayerState, now| step(&jam, own, true, now);
        assert_eq!(at(&own("", 0, false), 101_000), Step::Start(6000));
        assert_eq!(at(&own("spotify:track:x", 0, true), 101_000), Step::Start(6000));
        assert_eq!(at(&own(A, 6900, true), 101_000), Step::Stay, "near enough");
        assert_eq!(at(&own(A, 9000, true), 101_000), Step::Seek(6000));
        assert_eq!(at(&own(A, 6000, false), 101_000), Step::Seek(6000), "it goes on");
        let loading = PlayerState { buffering: true, ..own(A, 0, true) };
        assert_eq!(at(&loading, 101_000), Step::Stay, "it's on its way");
        // Heard two seconds from now, so it's not ahead.
        let waits = PlayerState { lead_ms: 2000, ..own(A, 8000, true) };
        assert_eq!(at(&waits, 101_000), Step::Stay);
    }

    #[test]
    fn around_the_change_of_songs_nothing_jumps() {
        let jam = Playing::new(&says(A, 5000, true), 0);
        assert_eq!(step(&jam, &own(B, 500, true), true, 290_000), Step::Stay, "it's at the next one a little sooner");
        assert_eq!(step(&jam, &own(B, 500, true), true, 150_000), Step::Start(55_000));
        assert_eq!(step(&jam, &own(A, 190_000, true), true, 400_000), Step::Stay, "the next one hasn't been told yet");
        let next = Playing::new(&says(B, 0, true), 0);
        assert_eq!(step(&next, &own(A, 199_500, true), true, 100_500), Step::Stay, "it's about to come here too");
        assert_eq!(step(&next, &own(A, 150_000, true), true, 100_500), Step::Start(500));
    }

    #[test]
    fn it_pauses_with_the_jam_or_alone() {
        let paused = Playing::new(&says(A, 5000, false), 0);
        assert_eq!(step(&paused, &own(A, 5000, true), true, 0), Step::Pause);
        assert_eq!(step(&paused, &own(A, 5000, false), true, 0), Step::Stay);
        assert_eq!(step(&paused, &own("", 0, false), true, 0), Step::Start(5000), "its song is shown");
        let jam = Playing::new(&says(A, 5000, true), 0);
        assert_eq!(step(&jam, &own(A, 5000, true), false, 101_000), Step::Pause);
        assert_eq!(step(&jam, &own(B, 5000, false), false, 101_000), Step::Stay);
    }
}
