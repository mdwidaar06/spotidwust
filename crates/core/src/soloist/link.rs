//! The line to a running Spotify Soloist: its own WebSocket, on this computer
//! only (<https://developer.spotify.com/documentation/soloist/reference/websocket-api>).
//!
//! It says what plays and where the song is as soon as that changes, and takes
//! play, pause, seek and volume without the way through Spotify's servers. It
//! can't start a list at a chosen song or change the queue: that stays with
//! the Web API. It never carries any sound.
use crate::engine::PlayerState;
use crate::events::{Event, Events};
use crate::queue::{Item, Named, Repeat};
use crate::web::id_of;
use crate::Transport;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::Message;

/// How long to wait before trying the line again.
const AGAIN: Duration = Duration::from_millis(500);
/// Soloist opens its port soon after it starts, or not at all.
const TRIES: u32 = 40;

/// What Soloist said last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// The song plays on Soloist, and not on another of the account's devices.
    pub active: bool,
    /// Its bitrate is always 0: Soloist tells its quality in words.
    pub player: PlayerState,
}

/// A line that stays open as long as it can. Dropped, it closes.
pub struct Link {
    commands: UnboundedSender<Value>,
    heard: Arc<Mutex<Option<Heard>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Link {
    /// Opens a line to the Soloist on `port`. Needs a tokio runtime.
    pub fn open(port: u16, events: Events) -> Self {
        let (commands, orders) = unbounded_channel();
        let heard = Arc::<Mutex<Option<Heard>>>::default();
        let task = tokio::spawn(keep(port, orders, heard.clone(), events));
        Link { commands, heard, task }
    }

    /// The song plays on Soloist, and the line is open.
    pub fn active(&self) -> bool {
        self.heard.lock().as_ref().is_some_and(|h| h.active)
    }

    /// Asks Soloist for `action`. False if it can't be asked this way now.
    pub fn transport(&self, action: Transport) -> bool {
        self.active() && commands(action).into_iter().all(|c| self.commands.send(c).is_ok())
    }
}

/// A port nobody uses. Soloist is told to take it, which saves looking for the
/// file it would write a port of its own choice to.
pub fn free_port() -> Option<u16> {
    let socket = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    Some(socket.local_addr().ok()?.port())
}

async fn keep(port: u16, mut orders: UnboundedReceiver<Value>, heard: Arc<Mutex<Option<Heard>>>, events: Events) {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut tries = 0;
    while tries < TRIES {
        match talk(address, &mut orders, &heard, &events).await {
            // It was open: count anew.
            Ok(()) => tries = 0,
            Err(e) => log::debug!("the line to Soloist: {e}"),
        }
        if heard.lock().take().is_some() {
            events(Event::Soloist(None));
        }
        tries += 1;
        tokio::time::sleep(AGAIN).await;
    }
    log::info!("Soloist opened no line: it's steered through Spotify's Web API");
}

/// Talks to Soloist until the line closes.
async fn talk(address: SocketAddr, orders: &mut UnboundedReceiver<Value>, heard: &Mutex<Option<Heard>>, events: &Events) -> anyhow::Result<()> {
    let stream = TcpStream::connect(address).await?;
    stream.set_nodelay(true)?;
    let (line, _) = tokio_tungstenite::client_async(format!("ws://{address}"), stream).await?;
    let (mut to, mut from) = line.split();
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some(order) = order else { return Ok(()) };
                if to.send(Message::text(order.to_string())).await.is_err() {
                    return Ok(());
                }
            }
            said = from.next() => {
                let Some(Ok(said)) = said else { return Ok(()) };
                let Message::Text(said) = said else { continue };
                let Ok(said) = serde_json::from_str::<Value>(&said) else { continue };
                if said["type"] == "error" {
                    log::warn!("Soloist: {}", said["message"].as_str().unwrap_or("something went wrong"));
                    continue;
                }
                let news = {
                    let mut heard = heard.lock();
                    let mut now = heard.clone().unwrap_or_default();
                    let known = take(&mut now, &said, SystemTime::now());
                    known.then(|| heard.insert(now).clone())
                };
                if let Some(news) = news {
                    events(Event::Soloist(Some(news)));
                }
            }
        }
    }
}

/// Puts one of Soloist's messages into `heard`. False: it says nothing of use.
fn take(heard: &mut Heard, said: &Value, now: SystemTime) -> bool {
    let p = &mut heard.player;
    p.ready = true;
    match said["type"].as_str().unwrap_or_default() {
        "auth_state" | "device_changed" => {}
        "playback_state" => {
            p.item = item(&said["item"]);
            status(p, &said["status"]);
        }
        "playback_changed" => status(p, &said["status"]),
        "volume_changed" | "options_changed" | "position_sync" => {}
        _ => return false,
    }
    if said["logged_in"] == false {
        heard.active = false;
    } else if let Some(active) = said["is_active"].as_bool() {
        heard.active = active;
    }
    if let Some(volume) = said["volume"].as_f64() {
        p.volume = (volume / 100.0).clamp(0.0, 1.0);
    }
    let options = &said["options"];
    if options.is_object() {
        p.shuffle = options["shuffle"] == true;
        p.repeat = match options["repeat"].as_str() {
            Some("context") => Repeat::Context,
            Some("track") => Repeat::Track,
            _ => Repeat::Off,
        };
    }
    let at = &said["position"];
    if let Some(ms) = at["position_ms"].as_f64() {
        // Where it was when it was said, and what has played since. A second at
        // most: the clocks are the same one, unless somebody just set it.
        let now = now.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as f64;
        let since = (now - at["timestamp_ms"].as_f64().unwrap_or(now)).clamp(0.0, 1000.0);
        p.position_ms = (ms + since * at["speed"].as_f64().unwrap_or(0.0)).max(0.0) as u32;
    }
    true
}

fn status(player: &mut PlayerState, status: &Value) {
    let Some(status) = status.as_str() else { return };
    player.playing = matches!(status, "playing" | "buffering");
    player.buffering = status == "buffering";
}

/// Soloist's own way to describe a song or an episode, as ours.
fn item(entity: &Value) -> Option<Item> {
    let uri = entity["uri"].as_str().filter(|uri| !uri.is_empty())?.to_string();
    let named = |entity: &Value| {
        let name = entity["decorations"]["identity"]["name"].as_str()?;
        Some(Named { id: id_of(entity["uri"].as_str().unwrap_or_default()).to_string(), name: name.to_string() })
    };
    let about = &entity["decorations"];
    let covers = about["visual_identity"]["cover"].as_array().map(Vec::as_slice).unwrap_or_default();
    // The size the player bar and the lists use, else what there is.
    let cover = ["default", "large", "small", "xlarge"].iter().find_map(|size| covers.iter().find(|c| c["size"] == *size)).or(covers.first());
    let parent = named(&about["parent"]["entity"]);
    let episode = entity["entity_type"] == "episode";
    let (album, show) = if episode { (None, parent) } else { (parent, None) };
    Some(Item {
        uid: 0,
        name: about["identity"]["name"].as_str().unwrap_or_default().to_string(),
        artists: about["creators"].as_array().map(|all| all.iter().filter_map(|c| named(&c["entity"])).collect()).unwrap_or_default(),
        album,
        show,
        image: cover.and_then(|c| c["url"].as_str()).map(str::to_string),
        duration_ms: about["playback"]["duration_ms"].as_f64().unwrap_or(0.0) as u32,
        explicit: about["playback"]["content_ratings"].as_array().is_some_and(|all| all.iter().any(|r| r == "explicit")),
        uri,
    })
}

/// What to send for `action`. `Toggle` isn't there: whoever asks knows what is wanted.
fn commands(action: Transport) -> Vec<Value> {
    let plain = |command: &str| vec![json!({ "type": "command", "command": command })];
    let set = |command: &str, on: bool| json!({ "type": "command", "command": command, "enabled": on });
    match action {
        Transport::Play | Transport::Toggle => plain("play"),
        Transport::Pause => plain("pause"),
        Transport::Next => plain("skip_next"),
        Transport::Previous => plain("skip_prev"),
        Transport::Seek(ms) => vec![json!({ "type": "command", "command": "seek", "position_ms": ms })],
        Transport::Volume(v) => vec![json!({ "type": "command", "command": "set_volume", "volume": (v.clamp(0.0, 1.0) * 100.0).round() as u32 })],
        Transport::Shuffle(on) => vec![set("set_shuffle", on)],
        // Off before on, as Spotify describes it.
        Transport::Repeat(Repeat::Track) => vec![set("set_repeat_context", false), set("set_repeat_track", true)],
        Transport::Repeat(repeat) => vec![set("set_repeat_track", false), set("set_repeat_context", repeat == Repeat::Context)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(ms)
    }

    /// The example in Spotify's documentation, with a cover and an album.
    fn playing() -> Value {
        json!({
            "type": "playback_state", "status": "playing",
            "item": { "uri": "spotify:track:abc", "entity_type": "track", "decorations": {
                "identity": { "name": "My Song" },
                "visual_identity": { "cover": [{ "url": "https://i.scdn.co/image/small", "size": "small" }, { "url": "https://i.scdn.co/image/usual", "size": "default" }] },
                "parent": { "entity": { "uri": "spotify:album:def", "entity_type": "album", "decorations": { "identity": { "name": "Album" } } } },
                "creators": [{ "entity": { "uri": "spotify:artist:ghi", "entity_type": "artist", "decorations": { "identity": { "name": "Artist" } } } }],
                "playback": { "duration_ms": 210000, "content_ratings": ["explicit"] } } },
            "position": { "position_ms": 45000, "timestamp_ms": 1_747_654_321_000u64, "speed": 1.0 },
            "volume": 65, "is_active": true,
            "options": { "shuffle": true, "repeat": "context", "playback_speed": 1.0, "modes": {} }
        })
    }

    #[test]
    fn a_whole_state_becomes_the_players() {
        let mut heard = Heard::default();
        assert!(take(&mut heard, &playing(), at(1_747_654_321_200)));
        let p = &heard.player;
        assert!(heard.active && p.playing && !p.buffering && p.shuffle);
        assert_eq!((p.position_ms, p.volume, p.repeat), (45_200, 0.65, Repeat::Context));
        let item = p.item.as_ref().unwrap();
        assert_eq!((item.name.as_str(), item.duration_ms, item.explicit), ("My Song", 210_000, true));
        assert_eq!(item.image.as_deref(), Some("https://i.scdn.co/image/usual"));
        assert_eq!(item.album, Some(Named { id: "def".into(), name: "Album".into() }));
        assert_eq!(item.artists, vec![Named { id: "ghi".into(), name: "Artist".into() }]);
    }

    #[test]
    fn small_news_changes_only_what_it_says() {
        let mut heard = Heard::default();
        take(&mut heard, &playing(), at(1_747_654_321_000));
        let before = heard.clone();
        assert!(take(&mut heard, &json!({ "type": "volume_changed", "volume": 42 }), at(0)));
        assert_eq!(heard.player, PlayerState { volume: 0.42, ..before.player.clone() });
        assert!(take(&mut heard, &json!({ "type": "playback_changed", "status": "paused" }), at(0)));
        assert!(!heard.player.playing && heard.player.item == before.player.item);
        assert!(take(&mut heard, &json!({ "type": "position_sync", "position": { "position_ms": 9000, "timestamp_ms": 5000, "speed": 0.0 } }), at(6000)));
        assert_eq!(heard.player.position_ms, 9000);
        // Off to the phone.
        assert!(take(&mut heard, &json!({ "type": "device_changed", "is_active": false }), at(0)));
        assert!(!heard.active);
        assert!(!take(&mut heard, &json!({ "type": "queue_changed", "upcoming": [] }), at(0)));
        assert!(!take(&mut heard, &json!([1, 2]), at(0)));
    }

    #[test]
    fn nothing_playing_and_a_wrong_clock_do_no_harm() {
        let mut heard = Heard::default();
        take(&mut heard, &json!({ "type": "playback_state", "status": "idle", "item": { "uri": "", "entity_type": "" }, "position": { "position_ms": 100, "timestamp_ms": 9_000_000, "speed": 1.0 } }), at(0));
        assert_eq!((heard.player.item, heard.player.position_ms), (None, 100));
    }

    #[test]
    fn one_way_of_repeating_goes_before_the_other_comes() {
        let sent = |action| commands(action).iter().map(|c| format!("{} {}", c["command"].as_str().unwrap(), c["enabled"])).collect::<Vec<_>>();
        assert_eq!(sent(Transport::Repeat(Repeat::Track)), ["set_repeat_context false", "set_repeat_track true"]);
        assert_eq!(sent(Transport::Repeat(Repeat::Off)), ["set_repeat_track false", "set_repeat_context false"]);
        assert_eq!(commands(Transport::Volume(0.504))[0]["volume"], 50);
    }

    /// A made-up Soloist on this computer: it speaks first, takes a command and hangs up.
    #[tokio::test]
    async fn the_line_brings_news_and_takes_commands() {
        let server = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = server.local_addr().unwrap().port();
        let (news, mut told) = unbounded_channel();
        let events: Events = Arc::new(move |event| {
            if let Event::Soloist(heard) = event {
                let _ = news.send(heard);
            }
        });
        let link = Link::open(port, events);
        assert!(!link.transport(Transport::Pause), "nobody there yet");
        let (stream, _) = server.accept().await.unwrap();
        let mut soloist = tokio_tungstenite::accept_async(stream).await.unwrap();
        soloist.send(Message::text(playing().to_string())).await.unwrap();
        assert!(told.recv().await.unwrap().unwrap().player.playing);
        assert!(link.active() && link.transport(Transport::Seek(30_000)));
        let order: Value = serde_json::from_str(soloist.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(order, json!({ "type": "command", "command": "seek", "position_ms": 30_000 }));
        drop(soloist);
        assert_eq!(told.recv().await.unwrap(), None);
        assert!(!link.active());
    }
}
