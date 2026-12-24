//! What Soloist says over its line, and what it can be asked
//! (<https://developer.spotify.com/documentation/soloist/reference/websocket-api>).
//!
//! It says what plays and where the song is as soon as that changes, and takes
//! the player's controls without the way through Spotify's servers. It can't
//! start a list at a chosen song, nor change its queue other than by adding to
//! it, and it never sends any sound.
use crate::engine::PlayerState;
use crate::queue::{Item, Named, Repeat, Snapshot};
use crate::web::{id_of, kind_of};
use crate::Transport;
use serde_json::{json, Value};
use std::time::{Duration, Instant, SystemTime};

/// How many of the songs to come are asked for.
const QUEUE: usize = 50;
/// How long after a song starts another volume is the new sound's, and not
/// somebody's: Soloist takes each one's own for its volume.
const FRESH: Duration = Duration::from_secs(2);

/// What Soloist plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// It plays here, and not on another of the account's devices.
    pub active: bool,
    /// Its bitrate is always 0: Soloist tells its quality in words.
    pub player: PlayerState,
    pub context: Option<Named>,
    pub context_uri: Option<String>,
}

impl Heard {
    /// Takes in what Soloist said, `since` the last time. False: it says nothing of use.
    pub fn take(&mut self, said: &Value, since: Duration) -> bool {
        // What it doesn't say again has gone on meanwhile.
        if self.player.playing && !self.player.buffering {
            self.player.position_ms = self.player.position_ms.saturating_add(since.as_millis().min(u32::MAX as u128) as u32);
        }
        take(self, said, SystemTime::now())
    }
}

fn context(heard: &mut Heard, entity: &Value) {
    heard.context_uri = entity["uri"].as_str().filter(|uri| !uri.is_empty()).map(str::to_string);
    heard.context = heard.context_uri.as_ref().and_then(|_| named(entity));
}

/// Puts one of Soloist's messages into `heard`. False: it says nothing of use.
fn take(heard: &mut Heard, said: &Value, now: SystemTime) -> bool {
    let p = &mut heard.player;
    p.ready = true;
    match said["type"].as_str().unwrap_or_default() {
        "auth_state" | "device_changed" => {}
        kind @ ("playback_state" | "track_changed") => {
            let next = item(&said["item"]);
            if next.as_ref().map(|i| &i.uri) != p.item.as_ref().map(|i| &i.uri) {
                p.position_ms = 0;
            }
            p.item = next;
            if kind == "playback_state" {
                status(p, &said["status"]);
                context(heard, &said["context"]);
            }
        }
        "playback_changed" => status(p, &said["status"]),
        "context_changed" => context(heard, &said["context"]),
        "volume_changed" | "options_changed" | "position_sync" => {}
        _ => return false,
    }
    let p = &mut heard.player;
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

fn named(entity: &Value) -> Option<Named> {
    let name = entity["decorations"]["identity"]["name"].as_str()?;
    Some(Named { id: id_of(entity["uri"].as_str().unwrap_or_default()).to_string(), name: name.to_string() })
}

/// Soloist's own way to describe a song or an episode, as ours.
fn item(entity: &Value) -> Option<Item> {
    let uri = entity["uri"].as_str().filter(|uri| !uri.is_empty())?.to_string();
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


/// What comes next, from a `queue_changed`. Songs further down may have no name yet.
pub fn queue(said: &Value, heard: &Heard) -> Snapshot {
    let mut next = Snapshot {
        current: heard.player.item.clone(),
        context_name: heard.context.as_ref().map(|c| c.name.clone()).filter(|name| !name.is_empty()),
        context_uri: heard.context_uri.clone(),
        shuffle: heard.player.shuffle,
        repeat: heard.player.repeat,
        ..Snapshot::default()
    };
    let entries = |list: &str| said[list].as_array().cloned().unwrap_or_default();
    for entry in entries("upcoming") {
        let Some(item) = item(&entry["item"]).map(Item::fresh) else { continue };
        // Spotify's lists end with markers that aren't songs.
        if !matches!(kind_of(&item.uri), "track" | "episode") {
            continue;
        }
        if entry["source"] == "queue" { &mut next.queue } else { &mut next.upcoming }.push(item);
    }
    next.history = entries("previous").iter().filter_map(|entry| item(&entry["item"])).map(Item::fresh).collect();
    next
}

fn command(what: &str) -> Value {
    json!({ "type": "command", "command": what })
}

pub fn ask(what: &str) -> Value {
    command(what)
}

pub fn ask_queue() -> Value {
    json!({ "type": "command", "command": "get_queue", "limit": QUEUE })
}

pub fn add(uri: &str) -> Value {
    json!({ "type": "command", "command": "add_to_queue", "uri": uri })
}

pub fn set_volume(percent: u32) -> Value {
    json!({ "type": "command", "command": "set_volume", "volume": percent.min(100) })
}

/// What to send for `action`. `playing`: whether it plays now, for `Toggle`.
pub fn commands(action: Transport, playing: bool) -> Vec<Value> {
    let set = |what: &str, on: bool| json!({ "type": "command", "command": what, "enabled": on });
    match action {
        Transport::Toggle => vec![command(if playing { "pause" } else { "play" })],
        Transport::Play => vec![command("play")],
        Transport::Pause => vec![command("pause")],
        Transport::Next => vec![command("skip_next")],
        Transport::Previous => vec![command("skip_prev")],
        Transport::Seek(ms) => vec![json!({ "type": "command", "command": "seek", "position_ms": ms })],
        Transport::Volume(v) => vec![set_volume((v.clamp(0.0, 1.0) * 100.0).round() as u32)],
        Transport::Shuffle(on) => vec![set("set_shuffle", on)],
        // Off before on, as Spotify describes it.
        Transport::Repeat(Repeat::Track) => vec![set("set_repeat_context", false), set("set_repeat_track", true)],
        Transport::Repeat(repeat) => vec![set("set_repeat_track", false), set("set_repeat_context", repeat == Repeat::Context)],
    }
}

/// Keeps the volume where it was set. Soloist would take that of each sound it
/// opens, often the full one, so one it reports just after a song started is
/// answered with the volume before.
pub struct Volume {
    kept: u32,
    /// Since when the song plays, and whether its volume was answered.
    fresh: Option<(Instant, bool)>,
}

impl Volume {
    pub fn new(kept: u32, now: Instant) -> Self {
        Self { kept, fresh: Some((now, false)) }
    }

    /// The user set it.
    pub fn set(&mut self, percent: u32) {
        self.kept = percent;
        self.fresh = None;
    }

    pub fn kept(&self) -> u32 {
        self.kept
    }

    /// Looks at what Soloist said. Returns the volume to ask for, if any.
    pub fn heard(&mut self, said: &Value, now: Instant) -> Option<u32> {
        let kind = said["type"].as_str().unwrap_or_default();
        if kind == "track_changed" || kind == "playback_changed" && matches!(said["status"].as_str(), Some("playing" | "buffering")) {
            let answered = self.fresh.is_some_and(|(at, answered)| answered && now - at < FRESH);
            self.fresh = Some((now, answered));
        }
        let percent = said["volume"].as_f64()?.clamp(0.0, 100.0).round() as u32;
        if percent == self.kept {
            return None;
        }
        match &mut self.fresh {
            Some((at, answered)) if now - *at < FRESH => (!std::mem::replace(answered, true)).then_some(self.kept),
            _ => {
                self.kept = percent;
                None
            }
        }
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
        // Paused ten seconds on: there it stays, though Soloist doesn't say where.
        assert!(take(&mut heard, &json!({ "type": "playback_changed", "status": "playing" }), at(0)));
        assert!(heard.take(&json!({ "type": "playback_changed", "status": "paused" }), Duration::from_secs(10)));
        assert!(heard.take(&json!({ "type": "volume_changed", "volume": 5 }), Duration::from_secs(10)));
        assert_eq!(heard.player.position_ms, 19_000);
        assert!(take(&mut heard, &json!({ "type": "track_changed", "item": { "uri": "spotify:track:next", "entity_type": "track" } }), at(0)));
        assert_eq!(heard.player.position_ms, 0);
    }

    #[test]
    fn nothing_playing_and_a_wrong_clock_do_no_harm() {
        let mut heard = Heard::default();
        take(&mut heard, &json!({ "type": "playback_state", "status": "idle", "item": { "uri": "", "entity_type": "" }, "position": { "position_ms": 100, "timestamp_ms": 9_000_000, "speed": 1.0 } }), at(0));
        assert_eq!((heard.player.item, heard.player.position_ms), (None, 100));
    }

    #[test]
    fn one_way_of_repeating_goes_before_the_other_comes() {
        let sent = |action| commands(action, false).iter().map(|c| format!("{} {}", c["command"].as_str().unwrap(), c["enabled"])).collect::<Vec<_>>();
        assert_eq!(sent(Transport::Repeat(Repeat::Track)), ["set_repeat_context false", "set_repeat_track true"]);
        assert_eq!(sent(Transport::Repeat(Repeat::Off)), ["set_repeat_track false", "set_repeat_context false"]);
        assert_eq!(commands(Transport::Volume(0.504), false)[0]["volume"], 50);
    }

    #[test]
    fn the_queue_is_told_apart_from_the_list() {
        let mut heard = Heard::default();
        take(&mut heard, &json!({ "type": "context_changed", "context": { "uri": "spotify:playlist:p", "entity_type": "playlist", "decorations": { "identity": { "name": "Mix" } } } }), at(0));
        let entry = |uri: &str, source: &str| json!({ "uid": uri, "source": source, "item": { "uri": uri, "entity_type": "track", "decorations": { "identity": { "name": "S" } } } });
        let bare = json!({ "uid": "x", "source": "autoplay", "item": { "uri": "spotify:track:c" } });
        let said = json!({ "type": "queue_changed", "previous": [entry("spotify:track:z", "context")], "upcoming": [entry("spotify:track:a", "queue"), entry("spotify:track:b", "context"), entry("spotify:delimiter", "context"), bare] });
        let next = queue(&said, &heard);
        let uris = |list: &[Item]| list.iter().map(|i| i.uri.clone()).collect::<Vec<_>>();
        assert_eq!((uris(&next.queue), uris(&next.upcoming), uris(&next.history)), (vec!["spotify:track:a".into()], vec!["spotify:track:b".into(), "spotify:track:c".into()], vec!["spotify:track:z".into()]));
        assert_eq!((next.context_name.as_deref(), next.context_uri.as_deref()), (Some("Mix"), Some("spotify:playlist:p")));
        assert!(next.upcoming[1].name.is_empty() && next.upcoming[0].uid != next.upcoming[1].uid);
    }

    #[test]
    fn a_new_song_does_not_change_the_volume() {
        let now = Instant::now();
        let after = |s| now + Duration::from_secs(s);
        let said = |v: u32| json!({ "type": "volume_changed", "volume": v });
        let mut volume = Volume::new(40, now);
        assert_eq!(volume.heard(&said(100), after(1)), Some(40));
        assert_eq!(volume.heard(&said(100), after(1)), None, "asked once");
        assert_eq!(volume.heard(&said(40), after(1)), None);
        // Later, somebody turned it up on the phone.
        assert_eq!(volume.heard(&said(70), after(5)), None);
        assert_eq!(volume.kept(), 70);
        volume.heard(&json!({ "type": "track_changed" }), after(9));
        assert_eq!(volume.heard(&said(100), after(10)), Some(70));
        volume.set(20);
        assert_eq!((volume.heard(&said(20), after(10)), volume.kept()), (None, 20));
    }
}
