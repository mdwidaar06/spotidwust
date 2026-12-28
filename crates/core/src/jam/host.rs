//! A Jam started here.
//!
//! Spotify opens one for whatever device of the account plays, and does the
//! rest itself: it tells the others what that device plays, and passes on what
//! they ask of it, as from any remote control. Spotify Soloist and other
//! devices know how to play for one. The built-in player has to be a device
//! first, see [`super::speaker`].
use super::speaker::{self, Speaker};
use super::{info, lines, link_to, payload, refused, word, About, End, Word, AGAIN, ENDED};
use crate::engine::Engine;
use crate::events::{Event, Events};
use anyhow::{bail, ensure, Context as _, Result};
use futures_util::future::BoxFuture;
use futures_util::StreamExt;
use librespot_core::dealer::manager::{BoxedStream, Reply, RequestReply};
use librespot_core::error::ErrorKind;
use librespot_core::Session;
use librespot_protocol::connect::PutStateReason;
use parking_lot::Mutex;
use reqwest::Method;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Looks whether the Jam is still there, and who is in it.
const LOOK: Duration = Duration::from_secs(60);
/// What changes at the same moment is said together.
const TOGETHER: Duration = Duration::from_millis(120);
const MOVED: &str = "The music went to another device, and the Jam with it";

/// A connection to Spotify: the one there is, or a new one if that's gone.
pub type Dial = Arc<dyn Fn() -> BoxFuture<'static, Result<Session>> + Send + Sync>;

pub struct Host {
    /// The built-in player, if it's the one that plays for the Jam.
    engine: Option<Arc<Engine>>,
    /// Says that the built-in player does something else now.
    changed: Arc<tokio::sync::Notify>,
    dial: Dial,
    events: Events,
    session: Mutex<Session>,
    me: String,
    id: String,
    token: String,
    about: Mutex<About>,
    over: AtomicBool,
    wake: tokio::sync::Notify,
    runtime: tokio::runtime::Handle,
}

/// What comes over one connection.
struct Line {
    news: super::Lines,
    /// What the built-in player is asked to do.
    asked: Option<BoxedStream<RequestReply>>,
    speaker: Speaker,
    /// Spotify has said that the built-in player is the one that plays. What
    /// it says until then is about the one before.
    ours: bool,
}

/// Shows up among the account's devices: as the one that plays, or out of
/// sight, as Spotify only talks to those who are there.
async fn enter(session: &Session, me: &str, engine: Option<&Engine>) -> Result<Line> {
    let news = lines(session)?;
    let mut speaker = Speaker::new();
    let asked = match engine {
        Some(_) => Some(session.dealer().handle_for("hm://connect-state/v1/player/command")?),
        None => None,
    };
    crate::reorder::listen(session).await?;
    match engine {
        Some(engine) => {
            speaker.tell(session, engine, PutStateReason::NEW_DEVICE).await?;
            speaker.asked(0, String::new());
            speaker.tell(session, engine, PutStateReason::PLAYER_STATE_CHANGED).await?;
        }
        None => {
            super::announce(session, me).await?;
        }
    }
    Ok(Line { news, asked, speaker, ours: false })
}

async fn disappear(session: &Session, me: &str, plays: bool) {
    if plays {
        if let Err(e) = session.spclient().put_connect_state_inactive(false).await {
            log::debug!("the built-in player stops being a device: {e}");
        }
    }
    super::leave_devices(session, me).await;
}

impl Host {
    /// Starts a Jam. `engine`: the built-in player if it plays for it, else
    /// the account's device that plays now does. `changed` is told whenever
    /// the built-in player does something else.
    pub async fn start(engine: Option<Arc<Engine>>, changed: Arc<tokio::sync::Notify>, dial: Dial, events: Events) -> Result<Arc<Self>> {
        if let Some(engine) = &engine {
            ensure!(engine.queue.lock().current().is_some(), "Play something first, then start the Jam");
        }
        let session = dial().await?;
        let me = if engine.is_some() { session.device_id().to_string() } else { format!("hobs_{}", session.device_id()) };
        let line = enter(&session, &me, engine.as_deref()).await?;
        let opened = open(&session).await;
        let (id, token, about) = match opened {
            Ok(opened) => opened,
            Err(e) => {
                disappear(&session, &me, engine.is_some()).await;
                return Err(e);
            }
        };
        log::info!("started a Jam");
        let host = Arc::new(Self {
            engine,
            changed,
            dial,
            events,
            session: Mutex::new(session),
            me,
            id,
            token,
            about: Mutex::new(about),
            over: AtomicBool::new(false),
            wake: Default::default(),
            runtime: tokio::runtime::Handle::current(),
        });
        tokio::spawn(host.clone().follow(line));
        Ok(host)
    }

    pub fn about(&self) -> About {
        self.about.lock().clone()
    }

    pub fn on(&self) -> bool {
        !self.over.load(Ordering::Acquire)
    }

    /// Somebody came or went.
    fn people(&self, news: About) {
        let mut about = self.about.lock();
        if news.members.is_empty() || news.members == about.members {
            return;
        }
        about.members = news.members;
        if self.on() {
            (self.events)(Event::Jam(Some(about.clone())));
        }
    }

    fn finish(&self) -> bool {
        let first = !self.over.swap(true, Ordering::AcqRel);
        self.wake.notify_one();
        first
    }

    /// Ends it for everybody. The music goes on here.
    pub async fn end(&self) {
        if self.finish() {
            (self.events)(Event::Jam(None));
            self.say_goodbye().await;
        }
    }

    /// Ends it as the app closes, which waits a moment for that at most.
    pub fn close(self: &Arc<Self>) {
        if !self.finish() {
            return;
        }
        let (done, wait) = std::sync::mpsc::channel();
        let host = self.clone();
        self.runtime.spawn(async move {
            host.say_goodbye().await;
            let _ = done.send(());
        });
        let _ = wait.recv_timeout(Duration::from_millis(700));
    }

    async fn say_goodbye(&self) {
        let session = self.session.lock().clone();
        if let Err(e) = session.spclient().request_as_json(&Method::DELETE, &format!("/social-connect/v2/sessions/{}", self.id), None, None).await {
            log::info!("ending the Jam: {e}");
        }
        disappear(&session, &self.me, self.engine.is_some()).await;
    }

    async fn follow(self: Arc<Self>, mut line: Line) {
        let end = 'on: loop {
            match self.keep_up(line).await {
                End::Over(why) => break why,
                End::Lost => log::info!("the connection to the Jam is gone, coming back"),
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
                    let line = enter(&session, &self.me, self.engine.as_deref()).await?;
                    *self.session.lock() = session;
                    anyhow::Ok(line)
                };
                match again.await {
                    Ok(again) => {
                        line = again;
                        break;
                    }
                    Err(e) => log::info!("coming back to the Jam: {e:#}"),
                }
            }
        };
        if self.finish() {
            log::info!("the Jam: {end}");
            (self.events)(Event::JamOver(end));
            if self.engine.as_ref().is_some_and(|engine| engine.is_broken()) {
                // Nobody would hear anything in it any more.
                return self.say_goodbye().await;
            }
            let session = self.session.lock().clone();
            super::leave_devices(&session, &self.me).await;
        }
    }

    async fn keep_up(&self, mut line: Line) -> End {
        let session = self.session.lock().clone();
        let mut name = session.connection_id();
        let mut look = tokio::time::interval_at(tokio::time::Instant::now() + Duration::from_secs(3), LOOK);
        loop {
            let next = async {
                match &mut line.asked {
                    Some(asked) => asked.next().await,
                    None => std::future::pending().await,
                }
            };
            let mut reason = PutStateReason::PLAYER_STATE_CHANGED;
            tokio::select! {
                asked = next => match asked {
                    Some((request, reply)) => {
                        let Some(engine) = &self.engine else { continue };
                        log::debug!("the Jam asks: {}", request.command);
                        let ahead = line.speaker.ahead(&session);
                        // Whoever asked gets an answer, whatever Spotify takes to say about a song.
                        let obeyed = tokio::time::timeout(Duration::from_secs(8), speaker::obey(&session, engine, request.command, ahead)).await;
                        let done = match obeyed {
                            Ok(Ok(())) => true,
                            Ok(Err(e)) => { log::info!("the Jam asked for something: {e:#}"); false }
                            Err(_) => { log::info!("the Jam asked for something, and it took too long"); false }
                        };
                        let _ = reply.send(if done { Reply::Success } else { Reply::Failure });
                        line.speaker.asked(request.message_id, request.sent_by_device_id);
                    }
                    None => return End::Lost,
                },
                () = self.changed.notified(), if self.engine.is_some() => tokio::time::sleep(TOGETHER).await,
                plays = line.news.plays.next() => match plays {
                    Some(Ok(pushed)) if self.engine.is_some() => {
                        let active = super::cluster(pushed).map(|c| c.active_device_id).unwrap_or_default();
                        if gone(&mut line.ours, &active, &self.me) {
                            if let Some(engine) = &self.engine {
                                engine.pause();
                            }
                            return End::Over(MOVED);
                        }
                        continue;
                    }
                    Some(_) => continue,
                    None => return End::Lost,
                },
                said = line.news.words.next() => match said {
                    Some(Ok(pushed)) => {
                        match word(&payload(&pushed)) {
                            Word::Over(why) => return End::Over(why),
                            Word::People(people) => self.people(people),
                            Word::Nothing => {}
                        }
                        continue;
                    }
                    Some(Err(e)) => { log::debug!("a word about the Jam: {e}"); continue }
                    None => return End::Lost,
                },
                () = self.wake.notified() => {}
                _ = look.tick() => match self.look(&session).await {
                    Ok(true) => {}
                    Ok(false) => return End::Over(ENDED),
                    Err(e) => log::debug!("who is in the Jam: {e:#}"),
                },
            }
            if !self.on() || self.engine.as_ref().is_some_and(|engine| engine.is_broken()) {
                return End::Over("The Jam ended, because the player stopped");
            }
            if session.is_invalid() {
                return End::Lost;
            }
            // Opened again, the line has another name, and nothing comes over it until that's told.
            let now = session.connection_id();
            let renamed = now != name;
            if renamed {
                name = now;
                reason = PutStateReason::NEW_CONNECTION;
            }
            let told = match &self.engine {
                Some(engine) => line.speaker.tell(&session, engine, reason).await.map(|_| ()),
                None if renamed => super::announce(&session, &self.me).await.map(|_| ()),
                None => Ok(()),
            };
            if let Err(e) = told {
                log::info!("telling the Jam what plays: {e:#}");
            }
        }
    }

    /// Asks who is in it. False: it's over.
    async fn look(&self, session: &Session) -> Result<bool> {
        match session.spclient().request_as_json(&Method::GET, &format!("/social-connect/v2/sessions/info/{}", self.token), None, None).await {
            Ok(answer) => {
                self.people(info(&serde_json::from_slice(&answer).unwrap_or_default()).1);
                Ok(true)
            }
            Err(e) if e.kind == ErrorKind::NotFound => Ok(false),
            Err(e) => bail!("{e}"),
        }
    }
}

/// Opens a Jam: its id, its token, and what there is to say about it.
async fn open(session: &Session) -> Result<(String, String, About)> {
    let answer = session.spclient().request_as_json(&Method::GET, "/social-connect/v2/sessions/current_or_new?activate=true", None, None).await.map_err(|e| match e.kind {
        ErrorKind::PermissionDenied | ErrorKind::NotFound | ErrorKind::FailedPrecondition => {
            log::info!("starting a Jam: {e}");
            anyhow::anyhow!("Spotify doesn't let this account start a Jam here. It needs Premium, and something playing.")
        }
        ErrorKind::ResourceExhausted => refused(e),
        _ => anyhow::anyhow!("Couldn't start the Jam: {e}"),
    })?;
    opened(&serde_json::from_slice(&answer).unwrap_or_default())
}

fn opened(v: &serde_json::Value) -> Result<(String, String, About)> {
    let (id, mut about) = info(v);
    let id = id.context("Spotify didn't open a Jam")?;
    // It gives back the one the account is in already.
    ensure!(v["is_session_owner"].as_bool() != Some(false), "This account is in somebody else's Jam already. Leave that one first.");
    let token = v["join_session_token"].as_str().unwrap_or_default().to_string();
    ensure!(!token.is_empty(), "Spotify didn't say how others can join the Jam");
    about.own = true;
    about.link = link_to(&token);
    Ok((id, token, about))
}

/// Whether another device took over from this one, which was `ours` until now.
/// Spotify's own part in a Jam isn't one.
fn gone(ours: &mut bool, active: &str, me: &str) -> bool {
    *ours |= active == me;
    *ours && !active.is_empty() && active != me && !active.starts_with("social-connect")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_jam_of_ones_own_comes_with_a_link() {
        let session = json!({ "session_id": "s1", "session_owner_id": "u1", "join_session_token": "abcdefgh12", "is_session_owner": true, "session_members": [{ "id": "u1", "display_name": "Ada" }] });
        let (id, token, about) = opened(&session).unwrap();
        assert_eq!((id.as_str(), token.as_str(), about.host.as_str(), about.own), ("s1", "abcdefgh12", "Ada", true));
        assert!(super::super::invite(&about.link).is_some(), "what's shared is what's joined with");
        let mut others = session.clone();
        others["is_session_owner"] = json!(false);
        assert!(opened(&others).unwrap_err().to_string().contains("somebody else's"), "it's never taken for one's own, and never ended");
        assert!(opened(&json!({})).is_err());
    }

    #[test]
    fn it_notices_when_the_music_goes_elsewhere() {
        let mut ours = false;
        assert!(!gone(&mut ours, "phone", "me"), "that's the one that played before");
        for active in ["me", "", "social-connect-s1"] {
            assert!(!gone(&mut ours, active, "me"));
        }
        assert!(gone(&mut ours, "phone", "me"));
    }
}
