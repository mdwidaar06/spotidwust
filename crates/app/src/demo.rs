//! Demo mode (`SPOTIDWID_DEMO=1`): fills the interface with made-up songs,
//! generated covers and a playing song with a made-up waveform and tune,
//! without signing in or playing audio. For screenshots, layout
//! work and measuring the interface's own memory and CPU use.
use crate::app::controls::{Device, Found};
use crate::app::engine::{Eng, KeyDraft};
use crate::app::settings::{Set, Tab};
use crate::app::updates::{running, Card, Fetch};
use crate::app::{App, Jm, Message, Mini, Page, Pnl, Wgt};
use crate::prefs::Panel;
use crate::covers::Loaded;
use iced::widget::image;
use iced::Task;
use spotidwid_core::color::{pick_color, Rgb};
use spotidwid_core::lyrics::{Line, Lyrics, Word};
use spotidwid_core::queue::{Item, Named, Queue};
use spotidwid_core::update::{newer, Asset, Platform, Release, Update, Version};
use std::sync::LazyLock;
use std::time::Duration;

mod tune;
pub use tune::hear;

pub fn enabled() -> bool {
    static ON: LazyLock<bool> = LazyLock::new(|| std::env::var("SPOTIDWID_DEMO").is_ok_and(|v| v == "1"));
    *ON
}

/// Once the main window is up, opens what `SPOTIDWID_DEMO_OPEN` lists (demo
/// mode only), for the window smoke test (`.github/workflows/native-smoke.yml`):
/// `mini` switches to the mini player, `widget` opens the pop-out player
/// (pinned unless settings.json says otherwise), `bar` the one under the Mac's menu bar. For example `mini,widget`.
pub fn open_at_start(opened: Message) -> Task<Message> {
    let wanted = std::env::var("SPOTIDWID_DEMO_OPEN").unwrap_or_default();
    open_messages(&wanted).into_iter().fold(Task::done(opened), |task, message| task.chain(Task::done(message)))
}

fn open_messages(wanted: &str) -> Vec<Message> {
    wanted
        .split(',')
        .filter_map(|what| match what.trim() {
            "mini" => Some(Message::Mini(Mini::Toggle)),
            "bar" => Some(Message::Widget(Wgt::Bar(crate::app::widget::Icon { middle: 1000.0, below: 30.0, sides: (0.0, 1280.0) }))),
            "widget" => Some(Message::Widget(Wgt::Toggle)),
            // Setting Soloist up, with a made-up key: it stops where the user would pair it for a while.
            "soloist" => Some(Eng::SetUp.into()),
            "soloist-key" => Some(Message::Engine(Eng::KeyInput(KeyDraft::new("demo-key".into())))),
            "soloist-go" => Some(Eng::SaveKey.into()),
            "refused" => Some(Message::Ext(crate::platform::Ext::Core(Box::new(spotidwid_core::Event::KeyRefused)))),
            "jam" => Some(Jm::Link("https://open.spotify.com/socialsession/demo0000000000000000".into()).into()),
            "jam-start" => Some(Jm::Start.into()),
            "jam-go" => Some(Jm::Join.into()),
            "full" => Some(Message::Panel(Pnl::Full(true))),
            "friends" => Some(Message::Panel(Pnl::Toggle(Panel::Friends))),
            "soloist-help" => Some(Eng::Help.into()),
            // Its parts by name: `settings` first.
            "settings" => Some(Message::Go(Page::Settings)),
            // A part of Settings by its name, or a page such as `artist:artist2`.
            what => (Tab::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(what)).map(|t| Set::Tab(t).into())).or_else(|| Page::parse(what).map(Message::Go)),
        })
        .collect()
}

const SONGS: &[(&str, &str, &str)] = &[
    ("Neon Harbour", "Lumen Avenue", "Night Transit"),
    ("Paper Satellites", "The Quiet Arcade", "Low Orbit"),
    ("Glasshouse", "Mira Vale", "Glasshouse"),
    ("Saltwater Static", "Coastline FM", "Shorelines"),
    ("Velvet Engine", "Hollow Pines", "Machines in Bloom"),
    ("Afterglow Avenue", "Lumen Avenue", "Night Transit"),
    ("Small Hours", "June Okafor", "Small Hours"),
    ("Copper Skies", "Northbound", "Weathervane"),
    ("Kite Season", "The Quiet Arcade", "Low Orbit"),
    ("Midnight Arcade", "Polaroid Kids", "Flash"),
    ("Silver Lining Loop", "Mira Vale", "Glasshouse"),
    ("Undertow", "Coastline FM", "Shorelines"),
];

/// A made-up cover, `size` px square (the same picture at any size).
fn cover(seed: usize, size: u32) -> (image::Handle, Option<Rgb>) {
    let hues = [(250, 60, 90), (60, 120, 250), (250, 170, 40), (40, 200, 160), (170, 80, 240), (240, 90, 160)];
    let (r, g, b) = hues[seed % hues.len()];
    let k64 = 64.0 / size as f32;
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let t = (x + y) as f32 / (2 * size) as f32;
            let (fx, fy) = (x as f32 * k64, y as f32 * k64);
            let ring = (((fx - 40.0).powi(2) + (fy - 22.0).powi(2)).sqrt() / 9.0).sin() * 0.12;
            let k = 0.45 + 0.55 * (1.0 - t) + ring;
            px.extend_from_slice(&[(r as f32 * k).min(255.0) as u8, (g as f32 * k).min(255.0) as u8, (b as f32 * k).min(255.0) as u8, 255]);
        }
    }
    let color = pick_color(&px);
    (image::Handle::from_rgba(size, size, px), color)
}

fn items() -> Vec<Item> {
    (0..120)
        .map(|i| {
            let (name, artist, album) = SONGS[i % SONGS.len()];
            Item {
                uid: 0,
                uri: format!("spotify:track:demo{i:018}"),
                name: name.to_string(),
                artists: vec![Named { id: format!("artist{}", first_with(|s| s.1 == artist)), name: artist.to_string() }],
                album: Some(Named { id: format!("album{}", first_with(|s| s.2 == album)), name: album.to_string() }),
                show: None,
                image: Some(format!("demo://cover/{}", i % 6)),
                duration_ms: 150_000 + (i as u32 * 7919) % 120_000,
                explicit: i % 5 == 2,
            }
        })
        .collect()
}

/// A plausible waveform: verses, a louder chorus, a fade.
fn waveform(duration_ms: u32) -> Vec<f32> {
    let n = (duration_ms / 100) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let section = if (0.28..0.45).contains(&t) || (0.62..0.82).contains(&t) { 0.95 } else { 0.62 };
            let fade = (t * 12.0).min(1.0) * ((1.0 - t) * 10.0).min(1.0);
            let wobble = 0.82 + 0.18 * ((i as f32 * 0.7).sin() * (i as f32 * 0.13).cos());
            (section * fade * wobble).clamp(0.05, 1.0)
        })
        .collect()
}

pub fn fill(app: &mut App) {
    app.auth.web = true;
    // As after the first sign-in: it asks which player to use.
    app.auth.playback = !std::env::var("SPOTIDWID_DEMO_OPEN").is_ok_and(|open| open.contains("soloist-welcome"));
    app.auth.engine_ready = true;
    app.auth.client_id_valid = true;
    app.auth.redirect_uri = "http://127.0.0.1:8989/login".into();
    app.ctl.eq.on = speakers().first().map(|s| s.name.clone());
    app.user_name = Some("Demo".into());
    app.me_id = Some("demo".into());
    // No picture: the account button shows its stand-in. The profile link
    // goes to Spotify's front page rather than anybody's real profile.
    app.account.profile = Some("https://open.spotify.com/".into());
    app.library.lists[0] = playlists().iter().filter_map(crate::app::library::Entry::from_playlist).collect();
    app.library.lists[1] = distinct(|s| s.2).into_iter().filter_map(|i| crate::app::library::Entry::from_album(&album_json(i))).collect();
    app.library.lists[2] = distinct(|s| s.1).into_iter().take(7).filter_map(|i| crate::app::library::Entry::from_artist(&artist_json(i))).collect();
    app.library.lists[3] = (0..3).filter_map(|i| crate::app::library::Entry::from_show(&show_json(i))).collect();
    app.library.loaded = [true; 4];
    app.library.marks = folders();
    app.library.refresh();
    for i in 0..6 {
        let (handle, color) = cover(i, 64);
        app.covers.want(&format!("demo://cover/{i}"));
        app.covers.put(format!("demo://cover/{i}"), Some(Loaded { handle, color, colors: Vec::new() }));
        // The Now Playing view's big cover.
        app.covers.put_handle(format!("demo://cover/{i}/big"), cover(i, 320).0);
    }
    let list = items();
    app.home.items = list[..40].to_vec();
    app.home.name = Some("Recently played".into());
    // A real queue: Recently played from its third song, three songs added.
    let mut queue = Queue::default();
    queue.play_context(app.home.items.clone(), 2, Some("Recently played".into()), None);
    queue.add(vec![list[54].clone(), list[61].clone(), list[81].clone()]);
    app.queue = queue.snapshot();
    // Every third song is in Liked Songs, so rows show both the add button and the tick.
    for (i, item) in list.iter().enumerate() {
        app.saving.known.insert(item.uri.clone(), demo_liked(i));
    }
    app.saving.total = Some(liked_songs().len() as u64);
    let item = queue.current().cloned().unwrap_or_default();
    app.panel.demo_queue = Some(queue);
    let at = item.duration_ms * 37 / 100;
    play(app, item, at);
    app.player.ready = true;
    app.home.selected = Some(2);
    if app.page == Page::Settings {
        app.page = Page::Home;
    }
}

/// `SPOTIDWID_DEMO_UPDATE`: `ask` shows the question about updates, `new` a
/// made-up newer version, `fetching` and `ready` the same one on its way and
/// here. Without it the demo shows neither card.
pub fn updates(app: &mut App) {
    let wanted = std::env::var("SPOTIDWID_DEMO_UPDATE").unwrap_or_default();
    match wanted.as_str() {
        "ask" => {
            app.prefs.updates = Default::default();
            app.updates.card = Some(Card::Ask);
        }
        "new" | "fetching" | "ready" => {
            app.prefs.updates = Default::default();
            app.prefs.updates.answer(true);
            app.checked(Ok(update()));
            app.updates.fetch = match wanted.as_str() {
                "fetching" => Fetch::Running { done: 9_300_000, total: 23_800_000 },
                "ready" => Fetch::Done("Spotidwid".into()),
                _ => Fetch::Not,
            };
            if wanted != "new" {
                app.updates.card = Some(Card::Own);
            }
        }
        _ => {}
    }
}

/// What a check finds in demo mode: two made-up releases above this one with
/// `SPOTIDWID_DEMO_UPDATE=new`, otherwise nothing.
pub fn update() -> Option<Update> {
    if !matches!(std::env::var("SPOTIDWID_DEMO_UPDATE").ok()?.as_str(), "new" | "fetching" | "ready") {
        return None;
    }
    let (now, platform) = (running(), Platform::here());
    let release = |version: Version, notes: &str| {
        let names = platform.file().into_iter().flat_map(|name| [name.to_string(), format!("{name}.sha256")]);
        let assets = names.map(|name| Asset { url: format!("https://github.com/{name}"), name, size: 23_800_000 }).collect();
        Release { version, notes: notes.into(), page: spotidwid_core::update::PAGE.into(), assets }
    };
    let next = release(
        Version(now.0, now.1 + 1, 0),
        "A quieter release with a few things people asked for.\n\n### New\n\
         - **Sleep timer** can fade the music out over the last minute.\n\
         - **Search** remembers what you opened, not only what you typed.\n  \
           - Clear it from the same list.\n\n\
         ### Fixed\n- The queue keeps its place when you drag a song to the end.\n\
         - Lyrics no longer jump after the computer wakes up.",
    );
    let fix = release(Version(now.0, now.1, now.2 + 1), "### Fixed\n- **Playback** starts again after the network drops.\n- Covers load at the right size on large screens.");
    newer(&[next, fix], now, platform)
}

/// Shows `item` playing from `position_ms`, without audio.
pub fn play(app: &mut App, item: Item, position_ms: u32) {
    app.waveform = if item.uri.starts_with("spotify:episode:") { Vec::new() } else { waveform(item.duration_ms) };
    app.waveform_track = item.track_id().to_string();
    app.player.position_ms = position_ms;
    app.player.playing = true;
    app.anchor = std::time::Instant::now();
    app.player.item = Some(item);
}

/// Made-up friends for the friend activity panel: a couple listening now,
/// the rest minutes to days ago, some with a picture (a demo cover) and some
/// with the stand-in. They have no user URI, so no profile link leads to a
/// real account.
pub fn friends(now_ms: u64) -> Vec<spotidwid_core::friends::Friend> {
    use spotidwid_core::friends::{Friend, Link};
    let list = items();
    // Name, minutes ago, song, picture, and where from.
    enum Place {
        Playlist(usize),
        Album,
        Artist,
    }
    let people: [(&str, u64, usize, Option<usize>, Place); 6] = [
        ("Nora Lindqvist", 0, 14, Some(2), Place::Playlist(0)),
        ("Theo Brandt", 3, 27, None, Place::Album),
        ("Sam Okafor", 12, 7, Some(4), Place::Playlist(5)),
        ("Iris Moreau", 190, 22, None, Place::Artist),
        ("Kenji Arai", 60 * 26, 45, Some(1), Place::Playlist(1)),
        ("Lena Park", 60 * 50, 16, None, Place::Album),
    ];
    people
        .into_iter()
        .map(|(name, minutes, song, picture, place)| {
            let item = &list[song];
            let artist = item.artists.first().cloned().unwrap_or_default();
            let album = item.album.clone().unwrap_or_default();
            let artist = Link { name: artist.name, uri: format!("spotify:artist:{}", artist.id) };
            let album = Link { name: album.name, uri: format!("spotify:album:{}", album.id) };
            let context = match place {
                Place::Playlist(i) => {
                    let p = playlist_json(i);
                    Link { name: p["name"].as_str().unwrap_or_default().into(), uri: p["uri"].as_str().unwrap_or_default().into() }
                }
                Place::Album => album.clone(),
                Place::Artist => Link { name: format!("{} Radio", artist.name), uri: artist.uri.clone() },
            };
            Friend {
                name: name.into(),
                uri: String::new(),
                image: picture.map(|n| format!("demo://cover/{n}")),
                track: Link { name: item.name.clone(), uri: item.uri.clone() },
                track_image: item.image.clone(),
                artist,
                album,
                context,
                timestamp: now_ms.saturating_sub(minutes * 60_000 + 20_000),
            }
        })
        .collect()
}

/// The demo song a friend played, with its length.
pub fn friend_item(uri: &str) -> Option<Item> {
    items().into_iter().find(|i| i.uri == uri)
}

/// The gradient colours of the playing demo song's cover: its own amber with
/// a warm red and a violet, like a real cover's palette.
pub fn album_palette() -> [Rgb; 3] {
    [cover(2, 64).1.unwrap_or(Rgb::ROSE), Rgb(0xe0, 0x3a, 0x52), Rgb(0x7a, 0x4c, 0xe6)]
}

/// The gradient for any demo song: its cover's colour with the same companions.
pub fn palette_for(item: &Item) -> [Rgb; 3] {
    let seed = item.image.as_deref().and_then(|u| u.rsplit('/').next()).and_then(|n| n.parse().ok()).unwrap_or(2);
    [cover(seed, 64).1.unwrap_or(Rgb::ROSE), Rgb(0xe0, 0x3a, 0x52), Rgb(0x7a, 0x4c, 0xe6)]
}

// Lyrics for the made-up songs, written for this demo.
const GLASSHOUSE: &[&str] = &[
    "Morning breaks against the panes",
    "Every colour finds a name",
    "I built this room from borrowed light",
    "And swore I'd never need the night",
    "♪",
    "Leaves are pressing at the glass",
    "Little shadows drifting past",
    "You knock twice and I hold my breath",
    "Afraid of what the sun has left",
    "So hold the light, hold the light",
    "Even when it's thin and white",
    "We can live inside the glow",
    "Glasshouse hearts are hard to throw",
    "Hold the light, hold the light",
    "Every crack lets in the night",
    "But the stars come through it too",
    "I see them all because of you",
    "♪",
    "Rain is writing on the roof",
    "Tiny letters, no excuse",
    "I read them out like they were mine",
    "A thousand ways to say it's fine",
    "Vines are climbing up the frame",
    "Nothing here will stay the same",
    "Open every window wide",
    "Let the weather come inside",
    "So hold the light, hold the light",
    "Even when it's thin and white",
    "We can live inside the glow",
    "Glasshouse hearts are hard to throw",
    "Hold the light, hold the light",
    "Every crack lets in the night",
    "But the stars come through it too",
    "I see them all because of you",
    "♪",
    "Morning breaks against the panes",
    "And everything I love remains",
];

const NIGHT_DRIVE: &[&str] = &[
    "Neon on the water line",
    "Engines humming out of time",
    "Every exit looks the same",
    "Every sign forgets my name",
    "Keep the windows halfway down",
    "Let the city spin around",
    "We were never going home",
    "We were only going on",
    "♪",
    "Count the bridges, count the lights",
    "Count the reasons for tonight",
    "If the road runs out of road",
    "We can drive on what we know",
    "Keep the windows halfway down",
    "Let the city spin around",
    "We were never going home",
    "We were only going on",
    "♪",
    "Neon on the water line",
    "Engines humming out of time",
];

/// Demo lyrics: timed by the line for most songs, by the word for a few,
/// plain for "Small Hours" and none for "Undertow".
pub fn lyrics(item: &Item) -> Lyrics {
    let name = item.name.as_str();
    let lines = match name {
        "Undertow" => return Lyrics::default(),
        "Glasshouse" => GLASSHOUSE,
        _ => NIGHT_DRIVE,
    };
    let synced = name != "Small Hours";
    let by_word = matches!(name, "Neon Harbour" | "Paper Satellites" | "Velvet Engine" | "Kite Season");
    let start = 9_000u32;
    let end = item.duration_ms.saturating_sub(6_000).max(start + 1_000);
    let step = (end - start) / lines.len() as u32;
    let line = |(i, text): (usize, &&str)| {
        let t = start + step * i as u32;
        Line { t: synced.then_some(t), text: text.to_string(), words: if by_word && *text != "♪" { words(text, t, step) } else { Vec::new() } }
    };
    Lyrics { lines: lines.iter().enumerate().map(line).collect(), source: "the Spotidwid demo".into() }
}

/// Made-up word times for a line that starts at `t`, with the next one `step`
/// ms later: long words take longer, and the last one is held.
fn words(text: &str, t: u32, step: u32) -> Vec<Word> {
    let last = text.rfind(' ').map_or(0, |i| i + 1);
    let starts = text.match_indices(' ').map(|(i, _)| i + 1);
    let mut words: Vec<Word> = std::iter::once(0).chain(starts).map(|at| Word { at, t: 0, end: None }).collect();
    let beats = |at: usize| (text[at..].split(' ').next().unwrap_or_default().len() as u32 + 2) * if at == last { 2 } else { 1 };
    let total: u32 = words.iter().map(|w| beats(w.at)).sum();
    let mut sung = 0;
    for w in &mut words {
        w.t = t + step * 4 / 5 * sung / total;
        sung += beats(w.at);
        w.end = Some(t + step * 4 / 5 * sung / total);
    }
    words
}

/// Spotify Connect devices for the devices menu, as `/me/player/devices`
/// lists them.
/// Soloist as it would come up, step by step.
pub fn soloist(run: u64) -> Task<Message> {
    use spotidwid_core::soloist::Status;
    let name = || "Spotidwid (1a2b)".to_string();
    let total = 30_000_000;
    let steps = [
        (900, Status::Downloading { received: 0, total }),
        (500, Status::Downloading { received: total * 2 / 5, total }),
        (700, Status::Downloading { received: total * 9 / 10, total }),
        (500, Status::Pairing { name: name(), program: "soloist.exe".into() }),
        (12_000, Status::Ready { name: name(), version: "1.0".into() }),
    ];
    steps.into_iter().fold(Task::none(), |before, (wait, status)| before.chain(Task::perform(tokio::time::sleep(Duration::from_millis(wait)), move |()| Eng::Told(run, status.clone()).into())))
}

pub fn soloist_found() -> Found {
    let device = |id: &str, name: &str, kind: &str| Device { id: id.into(), name: name.into(), kind: kind.into(), volume: Some(80), active: false };
    Found { list: vec![device("demosoloist", "Spotidwid (1a2b)", "Computer"), device("demodevice0", "Phone", "Smartphone")], playing: false }
}

pub fn devices() -> Vec<serde_json::Value> {
    [("Phone", "Smartphone", Some(62)), ("Kitchen speaker", "Speaker", Some(35)), ("Living room TV", "TV", None), ("Work laptop", "Computer", Some(80))]
        .iter()
        .enumerate()
        .map(|(i, (name, kind, volume))| {
            serde_json::json!({ "id": format!("demodevice{i}"), "name": name, "type": kind, "volume_percent": volume, "is_active": false, "is_restricted": false })
        })
        .collect()
}

const PLAYLISTS: &[(&str, &str)] = &[
    ("Late Night Drive", "demo"),
    ("Focus Flow", "demo"),
    ("Sunday Morning", "demo"),
    ("Gym Rotation", "demo"),
    ("Rainy Window", "ana"),
    ("Road Trip 2026", "demo"),
    ("Deep Cuts", "demo"),
    ("Kitchen Disco", "ana"),
];

fn playlist_json(i: usize) -> serde_json::Value {
    let (name, owner) = PLAYLISTS[i % PLAYLISTS.len()];
    serde_json::json!({
        "id": format!("demopl{i:016}"),
        "uri": format!("spotify:playlist:demopl{i:016}"),
        "name": name,
        "description": if i == 0 { "Neon, rain and empty roads. Updated every Friday." } else { "" },
        "owner": { "id": owner, "display_name": if owner == "demo" { "Demo" } else { "Ana" } },
        "images": [{ "url": format!("demo://cover/{}", (i + 1) % 6), "width": 300 }],
        "public": i.is_multiple_of(3),
        "collaborative": false,
        "followers": { "total": 12 * i },
        "snapshot_id": "demo",
    })
}

/// Two folders, one in the other.
fn folders() -> Vec<spotidwid_core::folders::Mark> {
    use spotidwid_core::folders::Mark;
    let ids: Vec<Mark> = playlists().iter().filter_map(|p| Some(Mark::Playlist(p["id"].as_str()?.into()))).collect();
    let folder = |id: &str, name: &str| Mark::Folder { id: id.into(), name: name.into() };
    let mut marks = ids[..3].to_vec();
    marks.push(folder("demof1", "Road trips"));
    marks.extend_from_slice(&ids[3..5]);
    marks.push(folder("demof2", "By the sea"));
    marks.push(ids[5].clone());
    marks.extend([Mark::End, Mark::End]);
    marks.extend_from_slice(&ids[6..]);
    marks
}

fn playlists() -> Vec<serde_json::Value> {
    (0..PLAYLISTS.len()).map(playlist_json).collect()
}

/// Made-up shelves for Home.
pub fn shelves() -> spotidwid_core::home::Shelves {
    let mix = |i: usize, name: String| {
        let who: Vec<&str> = (0..3).map(|k| SONGS[(i * 3 + k) % SONGS.len()].1).collect();
        serde_json::json!({
            "id": format!("demopl{i:016}"), "uri": format!("spotify:playlist:{}", format!("demopl{i:016}")), "name": name, "description": format!("{} and more", who.join(", ")),
            "images": [{ "url": format!("demo://cover/{}", (i + 1) % 6), "width": 300 }], "owner": { "id": "spotify", "display_name": "Spotify" },
        })
    };
    let made = ["Discover Weekly", "Release Radar", "Daily Mix 1", "Daily Mix 2", "Daily Mix 3", "Daily Mix 4", "On Repeat", "Repeat Rewind"];
    let mixes = ["Chill Mix", "Indie Mix", "Upbeat Mix", "90s Mix", "Moody Mix"];
    spotidwid_core::home::Shelves {
        made_for_you: made.iter().enumerate().map(|(i, name)| mix(i, name.to_string())).collect(),
        top_mixes: mixes.iter().enumerate().map(|(i, name)| mix(i + 4, name.to_string())).collect(),
        new_releases: distinct(|s| s.2).into_iter().rev().map(album_json).collect(),
    }
}

fn album_json(i: usize) -> serde_json::Value {
    let (_, artist, album) = SONGS[i % SONGS.len()];
    serde_json::json!({
        "id": format!("album{i}"),
        "uri": format!("spotify:album:album{i}"),
        "name": album,
        "artists": [{ "id": format!("artist{}", first_with(|s| s.1 == artist)), "name": artist }],
        "images": [{ "url": format!("demo://cover/{}", i % 6), "width": 300 }],
        "release_date": format!("{}-04-12", 2019 + i % 7),
    })
}

fn artist_json(i: usize) -> serde_json::Value {
    let (_, artist, _) = SONGS[i % SONGS.len()];
    serde_json::json!({
        "id": format!("artist{i}"),
        "uri": format!("spotify:artist:artist{i}"),
        "name": artist,
        "images": [{ "url": format!("demo://cover/{}", (i + 3) % 6), "width": 300 }],
    })
}

/// The demo's Liked Songs: every third song, newest first.
fn liked_songs() -> Vec<Item> {
    items().into_iter().enumerate().filter(|(i, _)| demo_liked(*i)).map(|(_, item)| item).collect()
}

/// Whether demo song `i` is in Liked Songs: every third song, shifted by one
/// each time the song names come round again, so that every name appears.
fn demo_liked(i: usize) -> bool {
    i % 3 == (i / SONGS.len()) % 3
}

/// Liked Songs as the Web API sends it: each song with when it was saved, newest first.
pub fn liked_entries() -> Vec<serde_json::Value> {
    let now = chrono::Utc::now();
    liked_songs()
        .iter()
        .enumerate()
        .map(|(k, item)| {
            let added = now - chrono::Duration::hours(30 * k as i64 + 3);
            serde_json::json!({ "added_at": added.to_rfc3339(), "track": track_json(item) })
        })
        .collect()
}

/// A demo song as the Web API would send it.
fn track_json(item: &Item) -> serde_json::Value {
    let cover = item.image.clone().unwrap_or_default();
    serde_json::json!({
        "uri": item.uri,
        "id": spotidwid_core::web::id_of(&item.uri),
        "name": item.name,
        "duration_ms": item.duration_ms,
        "explicit": item.explicit,
        "artists": item.artists.iter().map(|a| serde_json::json!({ "id": a.id, "name": a.name })).collect::<Vec<_>>(),
        "album": item.album.as_ref().map(|a| serde_json::json!({ "id": a.id, "name": a.name, "images": [{ "url": cover, "width": 300 }] })),
    })
}

/// A playlist or album page's details and songs, as the Web API sends them.
pub fn collection(kind: crate::app::library::EntryKind, id: &str) -> (serde_json::Value, Vec<serde_json::Value>) {
    let all = items();
    if kind == crate::app::library::EntryKind::Album {
        if let Some(release) = release(id) {
            return release;
        }
        let n: usize = id.trim_start_matches("album").parse().unwrap_or(0);
        let info = album_json(n);
        let name = info["name"].as_str().unwrap_or_default().to_string();
        let songs = all.iter().filter(|i| i.album.as_ref().is_some_and(|a| a.name == name)).take(12).map(track_json).collect();
        return (info, songs);
    }
    let n: usize = id.trim_start_matches("demopl").parse().unwrap_or(0);
    let info = playlist_json(n);
    let songs = all.iter().skip(n * 7).take(18 + n * 3).enumerate().map(|(k, i)| serde_json::json!({ "added_at": format!("2026-{:02}-{:02}T10:00:00Z", 1 + k % 12, 1 + k % 28), "item": track_json(i) })).collect();
    (info, songs)
}

/// Search results over the demo catalogue, shaped like the Web API's.
pub fn search(q: &str) -> serde_json::Value {
    let q = q.to_lowercase();
    let hit = |s: &str| s.to_lowercase().contains(&q);
    let mut seen = std::collections::HashSet::new();
    let tracks: Vec<_> = items()
        .iter()
        .filter(|i| hit(&i.name) || i.artists.iter().any(|a| hit(&a.name)) || i.album.as_ref().is_some_and(|a| hit(&a.name)))
        .filter(|i| seen.insert(i.name.clone()))
        .map(track_json)
        .collect();
    let albums: Vec<_> = distinct(|s| s.2).into_iter().map(album_json).filter(|a| hit(a["name"].as_str().unwrap_or_default()) || hit(a["artists"][0]["name"].as_str().unwrap_or_default())).collect();
    let artists: Vec<_> = distinct(|s| s.1).into_iter().map(artist_json).filter(|a| hit(a["name"].as_str().unwrap_or_default())).collect();
    let pls: Vec<_> = playlists().into_iter().filter(|p| hit(p["name"].as_str().unwrap_or_default())).collect();
    let shows: Vec<_> = (0..SHOWS.len()).map(show_json).filter(|s| hit(s["name"].as_str().unwrap_or_default()) || hit(s["publisher"].as_str().unwrap_or_default())).collect();
    serde_json::json!({
        "tracks": { "items": tracks },
        "albums": { "items": albums },
        "artists": { "items": artists },
        "playlists": { "items": pls },
        "shows": { "items": shows },
    })
}

// --- Artists, podcasts and top music ---------------------------------------

/// The SONGS index where an artist (or album) first appears: its demo id.
fn first_with(f: impl Fn(&(&'static str, &'static str, &'static str)) -> bool) -> usize {
    SONGS.iter().position(f).unwrap_or(0)
}

/// SONGS indexes that start a new artist (or album), in order.
fn distinct(key: fn(&(&'static str, &'static str, &'static str)) -> &'static str) -> Vec<usize> {
    (0..SONGS.len()).filter(|&i| first_with(|s| key(s) == key(&SONGS[i])) == i).collect()
}

/// A demo artist from its id: the SONGS index of its first song.
fn artist_index(id: &str) -> usize {
    let n: usize = id.trim_start_matches("artist").parse().unwrap_or(0);
    let name = SONGS[n % SONGS.len()].1;
    first_with(|s| s.1 == name)
}

/// The artist's place among the distinct artists (0..8).
fn rank(j: usize) -> usize {
    distinct(|s| s.1).iter().position(|&a| a == j).unwrap_or(0)
}

const ADJECTIVES: [&str; 8] = ["Blue", "Golden", "Quiet", "Paper", "Static", "Northern", "Silver", "Midnight"];
const NOUNS: [&str; 8] = ["Hour", "Tide", "Lanterns", "Rivers", "Engines", "Bloom", "Light", "Signal"];
const SINGLES: [&str; 8] = ["Afterglow", "Overpass", "Weightless", "Driftwood", "Sundial", "Halflight", "Ember", "Moth Light"];
const GENRES: [&[&str]; 8] = [
    &["synthwave", "indie pop"],
    &["dream pop", "bedroom pop"],
    &["art pop", "electropop"],
    &["surf rock", "indie rock"],
    &["post-rock", "ambient"],
    &["neo soul", "r&b"],
    &["folk", "americana"],
    &["power pop"],
];
const FOLLOWERS: [u64; 8] = [2_481_902, 873_455, 5_120_330, 312_908, 1_045_771, 64_210, 7_402_118, 19_377];
/// Older singles of the best-known demo artist: enough for "Show all".
const OLDER_SINGLES: [&str; 5] = ["Paper Moon", "Low Tide", "Glass Garden", "Slow Motion", "Static Hearts"];
/// Compilations by various artists that some demo artists appear on.
const VARIOUS: [(&str, &str); 2] = [("Night Drive Essentials", "2026-06-12"), ("Indie Rooftops 2026", "2025-12-05")];

/// One of an artist's other songs: on their second album, EP or latest single.
fn extra_track(j: usize, k: usize, album: (&str, &str), cover: usize) -> Item {
    let r = rank(j);
    let name = if k < 8 { format!("{} {}", ADJECTIVES[(r + k) % 8], NOUNS[k]) } else { SINGLES[r].to_string() };
    Item {
        uid: 0,
        uri: format!("spotify:track:demox{j:02}{k:02}"),
        name,
        artists: vec![Named { id: format!("artist{j}"), name: SONGS[j].1.to_string() }],
        album: Some(Named { id: album.0.to_string(), name: album.1.to_string() }),
        show: None,
        image: Some(format!("demo://cover/{cover}")),
        duration_ms: 158_000 + ((j * 31 + k * 17) as u32 * 7_919) % 112_000,
        explicit: (j + k) % 6 == 3,
    }
}

fn release_json(id: &str, name: &str, kind: &str, date: &str, cover: usize, tracks: usize, artists: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "uri": format!("spotify:album:{id}"),
        "name": name,
        "album_type": kind,
        "album_group": kind,
        "release_date": date,
        "release_date_precision": "day",
        "total_tracks": tracks,
        "images": [{ "url": format!("demo://cover/{cover}"), "width": 300 }],
        "artists": artists,
    })
}

/// The songs of the artist's own album in SONGS, one per title.
fn own_songs(j: usize) -> Vec<Item> {
    let mut seen = std::collections::HashSet::new();
    items().into_iter().filter(|i| i.artists[0].name == SONGS[j].1 && seen.insert(i.name.clone())).collect()
}

/// An artist's releases, newest last, as `/artists/{id}/albums` items with their songs.
fn releases(j: usize) -> Vec<(serde_json::Value, Vec<Item>)> {
    let r = rank(j);
    let (name, artist, album) = (SONGS[j].0, SONGS[j].1, SONGS[j].2);
    let me = serde_json::json!([{ "id": format!("artist{j}"), "name": artist }]);
    let mut out = Vec::new();
    // Their album from the demo catalogue (it has an album page already).
    let a = first_with(|s| s.2 == album);
    let info = album_json(a);
    let songs: Vec<Item> = own_songs(j).into_iter().filter(|i| i.album.as_ref().is_some_and(|al| al.name == album)).collect();
    let year = info["release_date"].as_str().unwrap_or("2020").chars().take(4).collect::<String>();
    out.push((release_json(&format!("album{a}"), album, "album", info["release_date"].as_str().unwrap_or_default(), a % 6, songs.len().max(1), me.clone()), songs));
    // A second album, named after its first song.
    let id = format!("rel{j:02}01");
    let first = extra_track(j, 0, ("", ""), 0).name;
    let tracks: Vec<Item> = (0..4).map(|k| extra_track(j, k, (&id, &first), (j + 1) % 6)).collect();
    out.push((release_json(&id, &first, "album", &format!("{}-10-{:02}", 2016 + r % 3, 7 + r), (j + 1) % 6, tracks.len(), me.clone()), tracks));
    // Their best-known song as a single, a few months before the album.
    let id = format!("rel{j:02}02");
    let single = Item { uri: format!("spotify:track:demos{j:02}02"), album: Some(Named { id: id.clone(), name: name.into() }), image: Some(format!("demo://cover/{}", (j + 2) % 6)), ..own_songs(j)[0].clone() };
    out.push((release_json(&id, name, "single", &format!("{year}-02-14"), (j + 2) % 6, 1, me.clone()), vec![single]));
    // An EP (Spotify calls it a single with more songs).
    let id = format!("rel{j:02}03");
    let ep = extra_track(j, 4, ("", ""), 0).name;
    let tracks: Vec<Item> = (4..8).map(|k| extra_track(j, k, (&id, &ep), (j + 4) % 6)).collect();
    out.push((release_json(&id, &ep, "single", &format!("2024-06-{:02}", 3 + r), (j + 4) % 6, tracks.len(), me.clone()), tracks));
    // The latest single.
    let id = format!("rel{j:02}04");
    let latest = SINGLES[r];
    out.push((release_json(&id, latest, "single", &format!("2026-11-{:02}", 20 - r), (j + 5) % 6, 1, me.clone()), vec![extra_track(j, 8, (&id, latest), (j + 5) % 6)]));
    // The best-known artist put out a single most years.
    if r == 0 {
        for (k, title) in OLDER_SINGLES.iter().enumerate() {
            let id = format!("rel{j:02}1{k}");
            let cover = (j + k + 1) % 6;
            let track = Item { name: title.to_string(), ..extra_track(j, 9 + k, (&id, title), cover) };
            out.push((release_json(&id, title, "single", &format!("{}-05-{:02}", 2021 - k, 10 + k), cover, 1, me.clone()), vec![track]));
        }
    }
    // Every other artist has an early-years compilation.
    if r.is_multiple_of(2) {
        let id = format!("rel{j:02}05");
        let title = format!("{artist}: Early Recordings");
        let mut tracks: Vec<Item> = own_songs(j);
        tracks.extend((0..2).map(|k| extra_track(j, k, ("", ""), 0)));
        for t in &mut tracks {
            t.album = Some(Named { id: id.clone(), name: title.clone() });
            t.image = Some(format!("demo://cover/{}", (j + 3) % 6));
        }
        out.push((release_json(&id, &title, "compilation", "2025-08-29", (j + 3) % 6, tracks.len(), me), tracks));
    }
    out
}

/// A compilation by various artists: one song each from three of them.
fn various(n: usize) -> (serde_json::Value, Vec<Item>) {
    let id = format!("rel99{n:02}");
    let (title, date) = VARIOUS[n % VARIOUS.len()];
    let artists = distinct(|s| s.1);
    let tracks: Vec<Item> = [n, n + 2, n + 5]
        .iter()
        .map(|r| {
            let j = artists[r % artists.len()];
            Item { album: Some(Named { id: id.clone(), name: title.into() }), image: Some(format!("demo://cover/{}", (n + 4) % 6)), ..own_songs(j)[0].clone() }
        })
        .collect();
    let va = serde_json::json!([{ "id": "", "name": "Various Artists" }]);
    (release_json(&id, title, "compilation", date, (n + 4) % 6, tracks.len(), va), tracks)
}

/// A demo release page ("rel" ids): its details and songs, as the Web API sends them.
fn release(id: &str) -> Option<(serde_json::Value, Vec<serde_json::Value>)> {
    let rest = id.strip_prefix("rel")?;
    let (j, n): (usize, usize) = (rest.get(..2)?.parse().ok()?, rest.get(2..4)?.parse().ok()?);
    let (info, tracks) = if j == 99 { various(n) } else { releases(j % SONGS.len()).into_iter().find(|(v, _)| v["id"] == id)? };
    Some((info, tracks.iter().map(track_json).collect()))
}

/// An artist page: details, popular songs and releases, as the Web API sends them.
pub fn artist(id: &str) -> (serde_json::Value, Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let j = artist_index(id);
    let r = rank(j);
    let mut info = artist_json(j);
    info["followers"] = serde_json::json!({ "total": FOLLOWERS[r] });
    info["genres"] = serde_json::json!(GENRES[r]);
    info["images"] = serde_json::json!([{ "url": format!("demo://cover/{}", (j + 3) % 6), "width": 640 }]);
    let all = releases(j);
    // Popular: the album songs, the latest single, then the second album and the EP.
    let mut popular: Vec<Item> = own_songs(j);
    for suffix in ["04", "01", "03"] {
        popular.extend(all.iter().filter(|(v, _)| v["id"].as_str().is_some_and(|i| i.starts_with("rel") && i.ends_with(suffix))).flat_map(|(_, t)| t.clone()));
    }
    let mut albums: Vec<serde_json::Value> = all.into_iter().map(|(v, _)| v).collect();
    for n in 0..VARIOUS.len() {
        let (mut v, tracks) = various(n);
        if tracks.iter().any(|t| t.artists[0].name == SONGS[j].1) {
            v["album_group"] = "appears_on".into();
            albums.push(v);
        }
    }
    (info, popular.iter().take(10).map(track_json).collect(), albums)
}

const SHOWS: [(&str, &str, &str, usize); 4] = [
    ("The Long Way Round", "Northwind Audio", "Slow travel stories from night trains, ferries and back roads, told by the people who live along the way.", 86),
    ("Signal & Noise", "Lumen Studios", "How music gets made. Each week a producer, engineer or songwriter takes one song apart, layer by layer.", 24),
    (
        "Small Kitchen Radio",
        "Ana Ruiz",
        "Weeknight cooking for tiny kitchens: one recipe, one story and twenty minutes, twice a week. Ana cooks along with listeners in flats, bedsits and camper vans, swapping big equipment for good habits: a sharp knife, one heavy pan and a well-stocked spice drawer. Every episode ends with a shopping list you can screenshot, and the recipes are on the show's website. Send in your own small-kitchen wins and disasters; the best ones are read out on Fridays.",
        240,
    ),
    ("Night Shift Science", "Polaroid Media", "Curious questions answered by the scientists who work while the rest of us sleep.", 12),
];
const TOPICS: [&[&str]; 4] = [
    &["Night train to Lisbon", "The ferry that waits for no one", "Walking the old salt road", "A week on the canals", "Snowbound in the Tatras", "The last bus to the coast", "Lighthouse keepers", "Cycling the Danube", "Island time", "Border towns"],
    &["Building a chorus", "The art of the demo", "Drums in a small room", "Writing to a click", "Mixing on headphones", "Synths on a budget", "Finding the hook", "When to stop"],
    &["Five-ingredient pasta", "One-pan Sunday", "Soup for a cold week", "The perfect omelette", "Bread without a mixer", "Spice drawer reset", "Leftover rice, three ways", "Pancakes for one", "A tiny-oven roast", "Salads that fill you up"],
    &["Why we dream", "Bioluminescent seas", "Owls and silent flight", "Skies without light pollution", "Sleep and memory", "Deep-sea vents"],
];
const LINES: [&str; 4] = [
    "We meet the people who make it happen and ask what keeps them going.",
    "Plus listener questions, a few mistakes and one very good tip.",
    "Recorded on location, with notes and links on the episode page.",
    "A shorter one this week, with a story we've wanted to tell for a long time.",
];

fn show_json(s: usize) -> serde_json::Value {
    let (name, publisher, description, total) = SHOWS[s % SHOWS.len()];
    serde_json::json!({
        "id": format!("demoshow{s}"),
        "uri": format!("spotify:show:demoshow{s}"),
        "name": name,
        "publisher": publisher,
        "description": description,
        "images": [{ "url": format!("demo://cover/{}", (s + 2) % 6), "width": 300 }],
        "total_episodes": total,
    })
}

/// Episode `k` of show `s`, newest first, with a resume point now and then.
fn episode_json(s: usize, k: usize) -> serde_json::Value {
    let (_, _, _, total) = SHOWS[s % SHOWS.len()];
    let topics = TOPICS[s % TOPICS.len()];
    let duration = ((18 + (s * 7 + k * 13) % 55) * 60_000 + (k * 7_919) % 60_000) as u64;
    // Weekly; the cooking show twice a week.
    let days = if s == 2 { k * 7 / 2 } else { k * 7 };
    let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).and_then(|d| d.checked_sub_days(chrono::Days::new(days as u64))).map(|d| d.to_string()).unwrap_or_default();
    let (played, resume) = match k {
        0 => (false, duration * 42 / 100),
        1 | 4 => (true, 0),
        3 => (false, duration * 81 / 100),
        _ if (s + k).is_multiple_of(6) => (true, 0),
        _ => (false, 0),
    };
    serde_json::json!({
        "id": format!("demoep{s}{k:04}"),
        "uri": format!("spotify:episode:demoep{s}{k:04}"),
        "type": "episode",
        "name": format!("Ep. {}: {}", total - k, topics[k % topics.len()]),
        "description": format!("{}. {}", topics[k % topics.len()], LINES[(s + k) % LINES.len()]),
        "release_date": date,
        "release_date_precision": "day",
        "duration_ms": duration,
        "explicit": k % 9 == 4,
        "images": [{ "url": format!("demo://cover/{}", (s + 2) % 6), "width": 300 }],
        "resume_point": { "fully_played": played, "resume_position_ms": resume },
    })
}

/// A podcast page: the show and its episodes, newest first.
pub fn show(id: &str) -> (serde_json::Value, Vec<serde_json::Value>) {
    let s: usize = id.trim_start_matches("demoshow").parse().unwrap_or(0) % SHOWS.len();
    (show_json(s), (0..SHOWS[s].3).map(|k| episode_json(s, k)).collect())
}

/// Your Episodes, most recently saved first, as `/me/episodes` items.
pub fn saved_episodes() -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = (0..SHOWS.len())
        .flat_map(|s| (0..SHOWS[s].3.min(40)).filter(move |k| (s + k) % 5 == 1).map(move |k| (s, k)))
        .map(|(s, k)| {
            let mut e = episode_json(s, k);
            e["show"] = show_json(s);
            serde_json::json!({ "added_at": format!("{}T08:00:00Z", e["release_date"].as_str().unwrap_or_default()), "episode": e })
        })
        .collect();
    out.sort_by(|a, b| b["added_at"].as_str().cmp(&a["added_at"].as_str()));
    out
}

/// A stable shuffle key, different for each time range.
fn mix(seed: u64, text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325 ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15), |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Your top songs and artists for a time range, as `/me/top/...` pages.
pub fn top(range: &str) -> (serde_json::Value, serde_json::Value) {
    let seed = match range {
        "short_term" => 1,
        "medium_term" => 2,
        _ => 3,
    };
    let mut seen = std::collections::HashSet::new();
    let mut pool: Vec<Item> = items().into_iter().filter(|i| seen.insert(i.name.clone())).collect();
    for j in distinct(|s| s.1) {
        pool.extend(releases(j).into_iter().skip(1).flat_map(|(_, t)| t).filter(|t| t.uri.starts_with("spotify:track:demox")));
    }
    let mut uris = std::collections::HashSet::new();
    pool.retain(|t| uris.insert(t.uri.clone()));
    pool.sort_by_key(|i| mix(seed, &i.uri));
    let mut artists = distinct(|s| s.1);
    artists.sort_by_key(|&j| mix(seed, SONGS[j].1));
    let artists: Vec<serde_json::Value> = artists.into_iter().map(|j| artist(&format!("artist{j}")).0).collect();
    (serde_json::json!({ "items": pool.iter().take(50).map(track_json).collect::<Vec<_>>() }), serde_json::json!({ "items": artists }))
}

/// This computer's speakers, made up.
pub fn speakers() -> Vec<spotidwid_core::speakers::Speakers> {
    ["Speakers (Realtek Audio)", "Headphones (USB Audio)", "Living room TV (HDMI)"].map(|name| spotidwid_core::speakers::Speakers { id: name.into(), name: name.into() }).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_what_the_list_names() {
        let messages = open_messages(" mini, widget ,later");
        assert!(matches!(messages.as_slice(), [Message::Mini(Mini::Toggle), Message::Widget(Wgt::Toggle)]));
        assert!(open_messages("").is_empty());
    }
}
