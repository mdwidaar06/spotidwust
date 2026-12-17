//! Demo mode (`SPOTIDWID_DEMO=1`): fills the interface with made-up songs,
//! generated covers and a playing song with a synthetic waveform and
//! spectrum, without signing in or playing audio. For screenshots, layout
//! work and measuring the interface's own memory and CPU use.
use crate::app::{App, Page};
use crate::covers::Loaded;
use iced::widget::image;
use spotidwid_core::color::{pick_color, Rgb};
use spotidwid_core::lyrics::{Line, Lyrics};
use spotidwid_core::queue::{Item, Named, Queue};

pub fn enabled() -> bool {
    std::env::var("SPOTIDWID_DEMO").is_ok_and(|v| v == "1")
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
                artists: vec![Named { id: format!("artist{}", i % 7), name: artist.to_string() }],
                album: Some(Named { id: format!("album{}", i % 9), name: album.to_string() }),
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
    app.auth.playback = true;
    app.auth.engine_ready = true;
    app.auth.client_id_valid = true;
    app.user_name = Some("Demo".into());
    app.me_id = Some("demo".into());
    app.library.lists[0] = playlists().iter().filter_map(crate::app::library::Entry::from_playlist).collect();
    app.library.lists[1] = (0..9).filter_map(|i| crate::app::library::Entry::from_album(&album_json(i))).collect();
    app.library.lists[2] = (0..7).filter_map(|i| crate::app::library::Entry::from_artist(&artist_json(i))).collect();
    app.library.loaded = [true; 4];
    app.library.shown = (0..app.library.lists[0].len()).collect();
    for i in 0..6 {
        let (handle, color) = cover(i, 64);
        app.covers.want(&format!("demo://cover/{i}"));
        app.covers.put(format!("demo://cover/{i}"), Some(Loaded { handle, color, palette: None }));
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
    app.liked.items = list;
    app.liked.name = Some("Liked Songs".into());
    let item = queue.current().cloned().unwrap_or_default();
    app.panel.demo_queue = Some(queue);
    play(app, &item);
    app.player.position_ms = item.duration_ms * 37 / 100;
    app.player.ready = true;
    app.home.selected = Some(2);
    if app.page == Page::Settings {
        app.page = Page::Home;
    }
}

/// A moving spectrum for the visualiser.
pub fn spectrum(t: f32, out: &mut [f32; 64]) {
    for (i, v) in out.iter_mut().enumerate() {
        let x = i as f32 / 64.0;
        let bass = (1.0 - x).powf(2.2) * (0.75 + 0.25 * (t * 7.3).sin().abs());
        let mid = (0.35 + 0.3 * ((t * 2.1 + x * 9.0).sin() * 0.5 + 0.5)) * (1.0 - x * 0.7);
        let shimmer = 0.15 * ((t * 11.0 + i as f32 * 1.7).sin() * 0.5 + 0.5) * x;
        *v = (bass * 0.6 + mid * 0.5 + shimmer).clamp(0.0, 1.0);
    }
}

/// A moving wave for the demo's oscilloscope: a bass line, a melody and a
/// little air, swelling with the same beat as the demo spectrum.
pub fn scope(t: f32) -> Vec<f32> {
    use std::f32::consts::TAU;
    let beat = 0.55 + 0.35 * (t * 7.3).sin().abs();
    (0..256)
        .map(|i| {
            let x = i as f32 / 256.0;
            let bass = (TAU * (x * 2.0 + t * 0.9)).sin() * 0.55;
            let melody = (TAU * (x * 7.0 - t * 1.7)).sin() * 0.25;
            let air = (TAU * (x * 23.0 + t * 5.0)).sin() * 0.08;
            ((bass + melody + air) * beat).clamp(-1.0, 1.0)
        })
        .collect()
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

/// Starts a demo song from the top (no audio: the interface plays along).
pub fn play(app: &mut App, item: &Item) {
    app.waveform = waveform(item.duration_ms);
    app.waveform_track = item.track_id().to_string();
    app.player.position_ms = 0;
    app.player.playing = true;
    app.player.item = Some(item.clone());
    app.liked_current = app.liked.items.iter().any(|i| i.uri == item.uri);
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

/// Demo lyrics: synced for most songs, plain for "Small Hours", none for "Undertow".
pub fn lyrics(item: &Item) -> Lyrics {
    let (lines, synced) = match item.name.as_str() {
        "Glasshouse" => (GLASSHOUSE, true),
        "Undertow" => return Lyrics::default(),
        "Small Hours" => (NIGHT_DRIVE, false),
        _ => (NIGHT_DRIVE, true),
    };
    let start = 9_000u32;
    let end = item.duration_ms.saturating_sub(6_000).max(start + 1_000);
    let step = (end - start) / lines.len() as u32;
    Lyrics {
        lines: lines.iter().enumerate().map(|(i, text)| Line { t: synced.then_some(start + step * i as u32), text: text.to_string() }).collect(),
        source: "the Spotidwid demo".into(),
    }
}

/// Spotify Connect devices for the devices menu, as `/me/player/devices`
/// lists them.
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

fn playlists() -> Vec<serde_json::Value> {
    (0..PLAYLISTS.len()).map(playlist_json).collect()
}

fn album_json(i: usize) -> serde_json::Value {
    let (_, artist, album) = SONGS[i % SONGS.len()];
    serde_json::json!({
        "id": format!("album{i}"),
        "uri": format!("spotify:album:album{i}"),
        "name": album,
        "artists": [{ "id": format!("artist{}", i % 7), "name": artist }],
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
    let albums: Vec<_> = (0..9).map(album_json).filter(|a| hit(a["name"].as_str().unwrap_or_default()) || hit(a["artists"][0]["name"].as_str().unwrap_or_default())).collect();
    let artists: Vec<_> = (0..7).map(artist_json).filter(|a| hit(a["name"].as_str().unwrap_or_default())).collect();
    let pls: Vec<_> = playlists().into_iter().filter(|p| hit(p["name"].as_str().unwrap_or_default())).collect();
    serde_json::json!({
        "tracks": { "items": tracks },
        "albums": { "items": albums },
        "artists": { "items": artists },
        "playlists": { "items": pls },
        "shows": { "items": [] },
    })
}
