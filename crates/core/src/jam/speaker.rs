//! The built-in player as one of the account's Spotify Connect devices, for as
//! long as it plays for a Jam. Spotify tells everybody in the Jam what this
//! device says it plays, and hands on what they ask for: a pause, the next
//! song, one for the queue. To the device a Jam is nothing special.
use crate::engine::{Engine, PlayerState};
use crate::queue::{Item, Repeat, Snapshot};
use crate::web::kind_of;
use anyhow::{bail, Result};
use librespot_core::dealer::protocol::{Command, PlayCommand, TransferCommand};
use librespot_core::{Session, SpotifyId};
use librespot_protocol::connect::{Capabilities, Cluster, Device, DeviceInfo, MemberType, PutStateReason, PutStateRequest};
use librespot_protocol::context::Context;
use librespot_protocol::context_track::ContextTrack;
use librespot_protocol::devices::DeviceType;
use librespot_protocol::player::{ContextIndex, ContextPlayerOptions, PlayOrigin, PlayerState as Told, ProvidedTrack, Restrictions, Suppressions};
use protobuf::{EnumOrUnknown, Message, MessageField};

/// How many of the songs to come and gone are told.
const NEXT: usize = 80;
const BEFORE: usize = 10;
/// How much of a list somebody starts is taken over, and how much of that lies before the song.
const LIST: usize = 300;
const LIST_BEFORE: usize = 30;
/// A song that began this much sooner or later than was said has been moved.
const MOVED: i64 = 700;

fn id() -> String {
    format!("{:032x}", rand::random::<u128>())
}

fn song(uri: &str) -> bool {
    matches!(kind_of(uri), "track" | "episode")
}

/// What was said last, to say only what's new.
#[derive(Debug, Clone, PartialEq)]
struct Said {
    song: Option<u64>,
    playing: bool,
    buffering: bool,
    shuffle: bool,
    repeat: Repeat,
    next: Vec<u64>,
    /// When the song began; while paused, minus where it is.
    began: i64,
}

impl Said {
    fn new(state: &PlayerState, next: &Snapshot, now: i64) -> Self {
        let at = at(state);
        Self {
            song: state.item.as_ref().map(|i| i.uid),
            playing: state.playing,
            buffering: state.buffering,
            shuffle: state.shuffle,
            repeat: state.repeat,
            next: next.queue.iter().chain(&next.upcoming).take(NEXT).map(|i| i.uid).collect(),
            began: if state.playing && !state.buffering { now - at } else { -at },
        }
    }

    fn same(&self, other: &Self) -> bool {
        (self.began - other.began).abs() < MOVED && Self { began: other.began, ..self.clone() } == *other
    }
}

/// What is heard now, in ms.
fn at(state: &PlayerState) -> i64 {
    (i64::from(state.position_ms) - i64::from(state.lead_ms)).max(0)
}

pub struct Speaker {
    said: Option<Said>,
    /// Which list plays, and the name of it playing.
    list: (Option<String>, String),
    /// Which song plays, and the name of it playing.
    playback: (Option<u64>, String),
    since: i64,
    messages: u32,
    /// The last thing asked of it, and by which device.
    asked: (u32, String),
    /// How much this computer's clock is ahead of Spotify's, in ms, once an answer said so.
    ahead: Option<i64>,
}

impl Speaker {
    pub fn new() -> Self {
        Self { said: None, list: (None, id()), playback: (None, id()), since: super::now_ms(), messages: 0, asked: Default::default(), ahead: None }
    }

    /// Something was asked of it: what it says next answers that.
    pub fn asked(&mut self, message: u32, by: String) {
        self.asked = (message, by);
        self.said = None;
    }

    /// Says what plays if that's news, or in any case with another `reason`.
    pub async fn tell(&mut self, session: &Session, engine: &Engine, reason: PutStateReason) -> Result<Option<Cluster>> {
        let (state, next) = (engine.state(), engine.snapshot());
        let now = super::now_ms();
        let said = Said::new(&state, &next, now);
        if reason == PutStateReason::PLAYER_STATE_CHANGED && self.said.as_ref().is_some_and(|before| before.same(&said)) {
            return Ok(None);
        }
        let now = now - self.ahead(session);
        let told = self.state(&state, &next, now);
        let request = self.request(session.device_id(), &session.client_id(), told, reason, now);
        let answer = session.spclient().put_connect_state_request(&request).await?;
        self.said = Some(said);
        let cluster = Cluster::parse_from_bytes(&answer)?;
        if cluster.server_timestamp_ms > 0 {
            // The quickest answer tells it best.
            let ahead = super::now_ms() - cluster.server_timestamp_ms;
            self.ahead = Some(self.ahead.map_or(ahead, |before| before.min(ahead)));
        }
        Ok(Some(cluster))
    }

    pub fn ahead(&self, session: &Session) -> i64 {
        self.ahead.unwrap_or(-session.time_delta() * 1000)
    }

    fn request(&mut self, me: &str, client: &str, told: Told, reason: PutStateReason, now: i64) -> PutStateRequest {
        self.messages += 1;
        let capabilities = Capabilities {
            can_be_player: true,
            is_controllable: true,
            is_observable: true,
            gaia_eq_connect_id: true,
            needs_full_player_state: true,
            command_acks: true,
            // Everybody has a volume of their own.
            disable_volume: true,
            supports_playlist_v2: true,
            supports_transfer_command: true,
            supports_command_request: true,
            supports_set_options_command: true,
            supports_gzip_pushes: true,
            supported_types: vec!["audio/track".into(), "audio/episode".into()],
            ..Default::default()
        };
        let info = DeviceInfo {
            can_play: true,
            name: "Spotidwid".into(),
            device_id: me.into(),
            device_type: EnumOrUnknown::new(DeviceType::COMPUTER),
            device_software_version: librespot_core::version::SEMVER.into(),
            spirc_version: librespot_core::version::SPOTIFY_SPIRC_VERSION.into(),
            client_id: client.into(),
            volume: u32::from(u16::MAX),
            capabilities: MessageField::some(capabilities),
            ..Default::default()
        };
        PutStateRequest {
            device: MessageField::some(Device { device_info: MessageField::some(info), player_state: MessageField::some(told), ..Default::default() }),
            member_type: EnumOrUnknown::new(MemberType::CONNECT_STATE),
            put_state_reason: EnumOrUnknown::new(reason),
            // Being there comes first, being the one that plays after.
            is_active: reason != PutStateReason::NEW_DEVICE,
            message_id: self.messages,
            last_command_message_id: self.asked.0,
            last_command_sent_by_device_id: self.asked.1.clone(),
            started_playing_at: self.since.max(0) as u64,
            has_been_playing_for_ms: (now - self.since).max(0) as u64,
            client_side_timestamp: now.max(0) as u64,
            ..Default::default()
        }
    }

    /// What plays, as Spotify's own players put it.
    fn state(&mut self, state: &PlayerState, next: &Snapshot, now: i64) -> Told {
        let context = next.context_uri.clone().unwrap_or_else(|| "spotify:web-api".into());
        if self.list.0.as_ref() != Some(&context) {
            self.list = (Some(context.clone()), id());
        }
        let current = state.item.as_ref();
        if self.playback.0 != current.map(|i| i.uid) {
            self.playback = (current.map(|i| i.uid), id());
        }
        let told = |list: &[Item], provider: &str| list.iter().map(|i| track(i, provider, &context)).collect::<Vec<_>>();
        let mut to_come = told(&next.queue, "queue");
        to_come.extend(told(&next.upcoming, "context"));
        to_come.truncate(NEXT);
        let mut before = told(&next.history[..next.history.len().min(BEFORE)], "context");
        before.reverse();
        // It only has to be another one when the songs to come are others.
        let revision = to_come.iter().fold(0xcbf2_9ce4_8422_2325_u64, |sum, t| t.uid.bytes().fold(sum, |sum, b| (sum ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)));
        Told {
            timestamp: now,
            context_url: format!("context://{context}"),
            context_uri: context.clone(),
            context_restrictions: MessageField::some(Restrictions::default()),
            restrictions: MessageField::some(Restrictions::default()),
            suppressions: MessageField::some(Suppressions::default()),
            play_origin: MessageField::some(PlayOrigin { feature_identifier: "spotidwid".into(), ..Default::default() }),
            index: MessageField::some(ContextIndex { page: 0, track: next.history.len() as u32, ..Default::default() }),
            track: current.map(|i| track(i, "context", &context)).into(),
            playback_id: self.playback.1.clone(),
            session_id: self.list.1.clone(),
            playback_speed: if state.playing && !state.buffering { 1.0 } else { 0.0 },
            position_as_of_timestamp: at(state),
            position: at(state),
            duration: current.map_or(0, |i| i64::from(i.duration_ms)),
            // Paused is still playing for Spotify; nothing at all isn't.
            is_playing: current.is_some(),
            is_paused: current.is_some() && !state.playing,
            is_buffering: state.buffering,
            options: MessageField::some(ContextPlayerOptions {
                shuffling_context: state.shuffle,
                repeating_context: state.repeat == Repeat::Context,
                repeating_track: state.repeat == Repeat::Track,
                ..Default::default()
            }),
            next_tracks: to_come,
            prev_tracks: before,
            queue_revision: revision.to_string(),
            ..Default::default()
        }
    }
}

fn track(item: &Item, provider: &str, context: &str) -> ProvidedTrack {
    let mut told = ProvidedTrack { uri: item.uri.clone(), uid: item.uid.to_string(), provider: provider.into(), ..Default::default() };
    let mut say = |key: &str, value: String| {
        if !value.is_empty() {
            told.metadata.insert(key.into(), value);
        }
    };
    say("title", item.name.clone());
    say("artist_name", item.artists.first().map(|a| a.name.clone()).unwrap_or_default());
    say("album_title", item.album.as_ref().map(|a| a.name.clone()).unwrap_or_default());
    say("duration", item.duration_ms.to_string());
    say("track_player", "audio".into());
    say("context_uri", context.into());
    say("entity_uri", context.into());
    if let Some(image) = item.image.as_ref().and_then(|url| url.strip_prefix("https://i.scdn.co/image/")) {
        for size in ["image_url", "image_small_url", "image_large_url", "image_xlarge_url"] {
            say(size, format!("spotify:image:{image}"));
        }
    }
    if provider == "queue" {
        say("is_queued", "true".into());
    }
    let whole = |of: &Option<crate::queue::Named>, kind: &str| of.as_ref().filter(|n| !n.id.is_empty()).map(|n| format!("spotify:{kind}:{}", crate::web::id_of(&n.id))).unwrap_or_default();
    told.album_uri = whole(&item.album, "album");
    told.artist_uri = whole(&item.artists.first().cloned(), "artist");
    told
}

// --- What it's asked -----------------------------------------------------------

/// Does what somebody in the Jam, or Spotify for them, asks of the player.
/// `ahead`: how much this computer's clock is ahead of Spotify's.
pub async fn obey(session: &Session, engine: &Engine, command: Command, ahead: i64) -> Result<()> {
    match command {
        Command::Pause(_) => engine.pause(),
        Command::Resume(_) => engine.play(),
        Command::SeekTo(to) => engine.seek(to.position),
        Command::SkipPrev(_) => engine.previous(),
        Command::SkipNext(to) => {
            let next = engine.snapshot();
            match to.track.as_ref().and_then(|track| find(&next, &track.uid, &track.uri)) {
                Some((list, index)) => engine.jump(list, index),
                None => engine.next(),
            }
        }
        Command::SetShufflingContext(on) => engine.set_shuffle(on.value),
        Command::SetRepeatingContext(on) => repeat(engine, Some(on.value), None),
        Command::SetRepeatingTrack(on) => repeat(engine, None, Some(on.value)),
        Command::SetOptions(to) => {
            if let Some(on) = to.shuffling_context {
                engine.set_shuffle(on);
            }
            repeat(engine, to.repeating_context, to.repeating_track);
        }
        Command::AddToQueue(add) => {
            let items = named(session, engine, &[(add.track.uid, add.track.uri)]).await;
            if items.is_empty() {
                bail!("that can't be played here");
            }
            engine.queue.lock().add(items);
            engine.emit_queue();
        }
        Command::SetQueue(to) => {
            let (queue, rest): (Vec<_>, Vec<_>) = to.next_tracks.into_iter().filter(|t| song(&t.uri)).partition(|t| t.provider == "queue");
            let list = |tracks: Vec<ProvidedTrack>| tracks.into_iter().map(|t| (t.uid, t.uri)).collect::<Vec<_>>();
            let (queue, rest) = (named(session, engine, &list(queue)).await, named(session, engine, &list(rest)).await);
            engine.arrange(queue, Some(rest), NEXT);
        }
        Command::Play(play) => start(session, engine, *play).await?,
        Command::Transfer(over) => take_over(session, engine, over, ahead).await?,
        // The list that plays has changed. What was taken over of it goes on.
        Command::UpdateContext(_) => {}
        Command::Unknown(what) => bail!("not something this player knows: {}", what["endpoint"].as_str().unwrap_or("?")),
    }
    Ok(())
}

fn repeat(engine: &Engine, context: Option<bool>, track: Option<bool>) {
    let was = engine.state().repeat;
    let now = repeated(was, context, track);
    if now != was {
        engine.set_repeat(now);
    }
}

fn repeated(was: Repeat, context: Option<bool>, track: Option<bool>) -> Repeat {
    let track = track.unwrap_or(was == Repeat::Track);
    let context = context.unwrap_or(was == Repeat::Context);
    if track { Repeat::Track } else if context { Repeat::Context } else { Repeat::Off }
}

/// Where the song is among those to come.
fn find(next: &Snapshot, uid: &str, uri: &str) -> Option<(crate::queue::List, usize)> {
    use crate::queue::List;
    let lists = [(List::Queue, &next.queue), (List::Context, &next.upcoming)];
    let by = |same: &dyn Fn(&Item) -> bool| lists.iter().find_map(|(list, items)| items.iter().position(same).map(|index| (*list, index)));
    by(&|i| !uid.is_empty() && i.uid.to_string() == uid).or_else(|| by(&|i| !uri.is_empty() && i.uri == uri))
}

/// These songs (by their names in the queue, and what they are) with all there
/// is to know of them. Those that aren't songs are left out.
async fn named(session: &Session, engine: &Engine, songs: &[(String, String)]) -> Vec<Item> {
    let next = engine.snapshot();
    let known: Vec<&Item> = next.queue.iter().chain(&next.upcoming).chain(&next.current).chain(&next.history).collect();
    let here = |uid: &str, uri: &str| known.iter().find(|i| i.uri == uri).or_else(|| known.iter().find(|i| uri.is_empty() && i.uid.to_string() == uid)).copied().cloned();
    let unknown: Vec<String> = songs.iter().filter(|(uid, uri)| song(uri) && here(uid, uri).is_none()).map(|(_, uri)| uri.clone()).collect();
    let mut found = Vec::new();
    for some in unknown.chunks(100) {
        match crate::details::songs(session, some).await {
            Ok(items) => found.extend(items),
            Err(e) => log::debug!("songs for the Jam: {e:#}"),
        }
    }
    songs.iter().filter_map(|(uid, uri)| here(uid, uri).or_else(|| found.iter().find(|i| i.uri == *uri).cloned())).collect()
}

fn uri_of(track: &ContextTrack) -> String {
    match track.uri() {
        "" => SpotifyId::from_raw(track.gid()).ok().map(|id| format!("spotify:track:{}", id.to_base62())).unwrap_or_default(),
        uri => uri.into(),
    }
}

/// The songs of a list, from what was sent along or else from Spotify.
async fn songs_of(session: &Session, context: &Context) -> Vec<(String, String)> {
    let read = |context: &Context| context.pages.iter().flat_map(|page| &page.tracks).map(|t| (t.uid().to_string(), uri_of(t))).filter(|(_, uri)| song(uri)).collect::<Vec<_>>();
    let sent = read(context);
    if !sent.is_empty() || context.uri().is_empty() {
        return sent;
    }
    match session.spclient().get_context(context.uri()).await {
        Ok(whole) => read(&whole),
        Err(e) => {
            log::debug!("a list for the Jam: {e}");
            Vec::new()
        }
    }
}

/// The part of a list around the song at `at`, and where that one is in it.
fn around(mut songs: Vec<(String, String)>, at: usize) -> (Vec<(String, String)>, usize) {
    let from = at.saturating_sub(LIST_BEFORE).min(songs.len());
    songs.drain(..from);
    songs.truncate(LIST);
    (songs, at - from)
}

fn list_name(context: &Context) -> (Option<String>, Option<String>) {
    let name = context.metadata.get("context_description").filter(|name| !name.is_empty()).cloned();
    (name, Some(context.uri().to_string()).filter(|uri| !uri.is_empty()))
}

async fn start(session: &Session, engine: &Engine, play: PlayCommand) -> Result<()> {
    let songs = songs_of(session, &play.context).await;
    let options = play.options;
    let skip = options.skip_to.unwrap_or_default();
    let by = |same: &dyn Fn(&(String, String)) -> bool| songs.iter().position(same);
    let index = (skip.track_uid.as_deref().filter(|uid| !uid.is_empty()).and_then(|to| by(&|(uid, _)| uid == to)))
        .or_else(|| skip.track_uri.as_deref().and_then(|to| by(&|(_, uri)| uri == to)))
        .or(skip.track_index.map(|i| i as usize).filter(|i| *i < songs.len()))
        .unwrap_or(0);
    let (songs, index) = around(songs, index);
    let Some((_, first)) = songs.get(index).cloned() else { bail!("nothing in it can be played here") };
    let items = named(session, engine, &songs).await;
    let index = items.iter().position(|i| i.uri == first).unwrap_or(0);
    if items.is_empty() {
        bail!("Spotify didn't say what's in it");
    }
    if let Some(on) = options.player_options_override.as_ref().and_then(|o| o.shuffling_context) {
        engine.set_shuffle(on);
    }
    let (name, uri) = list_name(&play.context);
    engine.play_context(items, index, name, uri, options.seek_to.unwrap_or(0));
    if options.initially_paused == Some(true) {
        engine.pause();
    }
    Ok(())
}

/// The whole Jam comes over from another player, or, after somebody changed
/// something, from this very one: then the song goes on undisturbed.
async fn take_over(session: &Session, engine: &Engine, over: TransferCommand, ahead: i64) -> Result<()> {
    let Some(data) = over.data else { return Ok(()) };
    let current = data.playback.current_track.as_ref().map(uri_of).unwrap_or_default();
    let queue: Vec<_> = data.queue.tracks.iter().map(|t| (t.uid().to_string(), uri_of(t))).filter(|(_, uri)| song(uri)).collect();
    if current.is_empty() {
        // There's nothing to play yet.
        return Ok(());
    }
    let context = data.current_session.context.clone().unwrap_or_default();
    let uid = data.current_session.current_uid();
    let place = |songs: &[(String, String)]| songs.iter().position(|(id, uri)| *uri == current && (uid.is_empty() || id == uid)).or_else(|| songs.iter().position(|(_, uri)| *uri == current));
    let state = engine.state();
    let queue = named(session, engine, &queue).await;
    if state.item.as_ref().is_some_and(|i| i.uri == current) {
        // Only what was sent along can be news.
        let sent = if context.pages.is_empty() { Vec::new() } else { songs_of(session, &context).await };
        let rest = match place(&sent) {
            Some(at) => Some(named(session, engine, &sent[at + 1..(at + 1 + LIST).min(sent.len())]).await),
            None => None,
        };
        engine.arrange(queue, rest, NEXT);
        return Ok(());
    }
    let mut songs = songs_of(session, &context).await;
    let index = place(&songs).unwrap_or_else(|| {
        songs.insert(0, (String::new(), current.clone()));
        0
    });
    let (songs, _) = around(songs, index);
    let items = named(session, engine, &songs).await;
    let Some(index) = items.iter().position(|i| i.uri == current) else { bail!("the song that plays can't be played here") };
    let paused = data.playback.is_paused();
    let now = super::now_ms() - ahead;
    let since = if paused || data.playback.timestamp() == 0 { 0 } else { (now - data.playback.timestamp()).clamp(0, 600_000) };
    let at = i64::from(data.playback.position_as_of_timestamp()) + since;
    let (name, uri) = list_name(&context);
    engine.play_context(items, index, name, uri, at.max(0) as u32);
    engine.arrange(queue, None, NEXT);
    if paused {
        engine.pause();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::{List, Named};

    fn item(uid: u64, name: &str) -> Item {
        Item { uid, uri: format!("spotify:track:{name}"), name: name.into(), duration_ms: 200_000, ..Item::default() }
    }

    fn playing() -> (PlayerState, Snapshot) {
        let current = Item { artists: vec![Named { id: "ar".into(), name: "Ada".into() }], image: Some("https://i.scdn.co/image/abc".into()), ..item(1, "a") };
        let state = PlayerState { ready: true, playing: true, position_ms: 5000, lead_ms: 1000, item: Some(current.clone()), ..PlayerState::default() };
        let next = Snapshot { current: Some(current), queue: vec![item(2, "q")], upcoming: vec![item(3, "b"), item(4, "c")], history: vec![item(6, "y"), item(5, "x")], context_uri: Some("spotify:playlist:p".into()), ..Snapshot::default() };
        (state, next)
    }

    #[test]
    fn it_says_what_plays_as_the_other_side_reads_it() {
        let (state, next) = playing();
        let mut speaker = Speaker::new();
        let told = speaker.state(&state, &next, 100_000);
        // Read by the very code that follows somebody else's Jam.
        let cluster = Cluster { active_device_id: "me".into(), player_state: MessageField::some(told.clone()), ..Default::default() };
        let read = super::super::Playing::new(&cluster, 0);
        assert_eq!((read.uri.as_str(), read.title.as_str(), read.playing, read.duration), ("spotify:track:a", "a", true, 200_000));
        assert_eq!(read.at(101_000), 5000, "what is heard, not what's on its way to the speakers");
        assert_eq!(read.next, ["spotify:track:q", "spotify:track:b", "spotify:track:c"]);
        assert_eq!(told.next_tracks.iter().map(|t| t.provider.as_str()).collect::<Vec<_>>(), ["queue", "context", "context"]);
        assert_eq!(told.prev_tracks.iter().map(|t| t.uid.as_str()).collect::<Vec<_>>(), ["5", "6"], "the oldest first");
        assert_eq!((told.track.artist_uri.as_str(), told.track.metadata["image_url"].as_str()), ("spotify:artist:ar", "spotify:image:abc"));
        // Paused, it's still the song that plays, at rest.
        let paused = speaker.state(&PlayerState { playing: false, ..state }, &next, 100_000);
        assert!(paused.is_playing && paused.is_paused && paused.playback_speed == 0.0);
        assert_eq!((&paused.playback_id, &paused.session_id, &paused.queue_revision), (&told.playback_id, &told.session_id, &told.queue_revision));
        let request = speaker.request("me", "client", paused, PutStateReason::PLAYER_STATE_CHANGED, 100_000);
        assert!(request.is_active && request.device.device_info.capabilities.can_be_player && !request.device.device_info.capabilities.hidden);
    }

    #[test]
    fn only_news_is_said() {
        let (state, next) = playing();
        let said = Said::new(&state, &next, 100_000);
        let later = PlayerState { position_ms: 15_000, ..state.clone() };
        assert!(said.same(&Said::new(&later, &next, 110_000)), "it just goes on");
        assert!(!said.same(&Said::new(&later, &next, 100_500)), "it was moved");
        assert!(!said.same(&Said::new(&PlayerState { playing: false, ..state.clone() }, &next, 100_000)));
        let other = Snapshot { queue: Vec::new(), ..next };
        assert!(!said.same(&Said::new(&state, &other, 100_000)));
    }

    #[test]
    fn songs_to_come_are_found_by_their_place_or_else_by_what_they_are() {
        let (_, next) = playing();
        assert_eq!(find(&next, "4", ""), Some((List::Context, 1)));
        assert_eq!(find(&next, "somebody's own", "spotify:track:q"), Some((List::Queue, 0)));
        assert_eq!(find(&next, "", ""), None);
    }

    #[test]
    fn repeating_is_two_switches_for_spotify() {
        assert_eq!(repeated(Repeat::Off, Some(true), None), Repeat::Context);
        assert_eq!(repeated(Repeat::Context, None, Some(true)), Repeat::Track);
        assert_eq!(repeated(Repeat::Track, Some(true), Some(false)), Repeat::Context);
        assert_eq!(repeated(Repeat::Track, Some(false), None), Repeat::Track);
    }

    #[test]
    fn of_a_long_list_the_part_around_the_song_is_taken() {
        let songs: Vec<_> = (0..1000).map(|i| (i.to_string(), String::new())).collect();
        let (part, at) = around(songs.clone(), 500);
        assert_eq!((part.len(), part[at].0.as_str()), (LIST, "500"));
        let (part, at) = around(songs, 3);
        assert_eq!((part[0].0.as_str(), at), ("0", 3));
        assert_eq!(around(Vec::new(), 0), (Vec::new(), 0));
    }
}
