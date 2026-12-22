//! Liked Songs as a playlist, and saving songs the way Spotify does now.
//!
//! Every song has an add button. It saves the song to Liked Songs, and once
//! the song is saved it turns into a tick that opens the "Save in" picker:
//! Liked Songs and your playlists, each ticked if the song is in it, a search
//! field, New playlist, and Done to apply the changes. "Add to playlist" in a
//! song's menu opens the same picker.
//!
//! Which songs are in Liked Songs is known from the list once it has loaded,
//! from changes made here, and otherwise from lookups for the rows on screen,
//! one request at a time. Which songs are in a playlist comes from that
//! playlist's songs, read when the picker needs them (a few playlists at a
//! time) and kept until the playlist changes on Spotify (its snapshot id).
use super::library::{Collection, EntryKind, Lib};
use super::{err, App, Message, Page, Sid};
use futures::StreamExt;
use iced::{Point, Task};
use serde_json::{json, Value};
use spotidwid_core::queue::Item;
use spotidwid_core::web::{self, Kind};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Songs asked about in one lookup (Spotify takes 40 per call).
const ASK_AT_ONCE: usize = 40;
/// Playlists read at once while the picker fills in its ticks.
const READ_AT_ONCE: usize = 4;
/// After a failed lookup, the add buttons wait this long before asking again.
const RETRY_AFTER: Duration = Duration::from_secs(30);
/// Songs read from one playlist for the picker, at most.
const PLAYLIST_MAX: usize = 10_000;

#[derive(Default)]
pub struct Saving {
    /// Song URI → whether it is in Liked Songs.
    pub known: HashMap<String, bool>,
    asking: bool,
    failed_at: Option<Instant>,
    /// How many songs Liked Songs has, before the list itself loads.
    pub total: Option<u64>,
    /// Playlist id → its songs, for the picker's ticks.
    songs: HashMap<String, Songs>,
    pub picker: Option<Picker>,
}

struct Songs {
    snapshot: Option<String>,
    uris: HashSet<String>,
}

/// The "Save in" picker.
#[derive(Debug)]
pub struct Picker {
    pub items: Vec<Item>,
    /// Where it was opened: it grows from here.
    pub at: Point,
    pub filter: String,
    /// Liked Songs ticked now, and when the picker opened.
    pub liked: bool,
    was_liked: bool,
    /// Playlists ticked now, and when the picker opened.
    pub chosen: HashSet<String>,
    had: HashSet<String>,
    /// Playlists whose songs are still being read: a spinner, not a tick box yet.
    pub reading: HashSet<String>,
    pub creating: bool,
}

impl Picker {
    /// Liked Songs takes songs, not episodes.
    pub fn can_like(&self) -> bool {
        self.items.iter().all(|i| i.uri.starts_with("spotify:track:"))
    }
    /// Done would change something.
    pub fn changed(&self) -> bool {
        self.liked != self.was_liked || self.chosen != self.had
    }
}

#[derive(Debug, Clone)]
pub enum Save {
    /// A song's add button, clicked here.
    Button(Item, Point),
    /// The player bar's add button, for the song playing.
    Current(Point),
    Close,
    Filter(String),
    ToggleLiked,
    Toggle(String),
    /// A playlist's songs, read for the picker (id, snapshot, song URIs).
    Songs(String, Option<String>, Result<Vec<String>, String>),
    Done,
    /// A new playlist named after the song, with the song in it.
    New,
    Created(Result<Value, String>),
    /// Which of these songs are in Liked Songs.
    Known(Vec<String>, Result<Vec<bool>, String>),
    /// Whether the song playing is in Liked Songs; None when Spotify didn't say.
    Now(String, Option<bool>),
    LikedTotal(Result<u64, String>),
    /// Saving or removing these songs failed on Spotify.
    LikedFailed(Vec<String>, String),
}

impl App {
    /// Whether a song is in Liked Songs, when that is known.
    pub fn is_liked(&self, uri: &str) -> Option<bool> {
        self.saving.known.get(uri).copied()
    }

    /// The song playing is in Liked Songs.
    pub fn liked_now(&self) -> bool {
        self.player.item.as_ref().is_some_and(|i| self.is_liked(&i.uri) == Some(true))
    }

    /// How many songs Liked Songs has.
    pub fn liked_count(&self) -> u64 {
        match self.collections.get(&Page::Liked) {
            Some(c) if !c.loading && c.error.is_none() => c.all.len() as u64,
            _ => self.saving.total.unwrap_or(0),
        }
    }

    /// Opens Liked Songs like a playlist: the newest first, with when each was saved.
    pub(super) fn load_liked(&mut self) -> Task<Message> {
        let page = Page::Liked;
        self.forget_failed(page);
        if self.collections.contains_key(&page) {
            return self.visible_covers(page);
        }
        self.collections.insert(page, Collection::liked(self.list_height));
        let info = json!({
            "name": "Liked Songs",
            "uri": "spotify:collection:tracks",
            "owner": { "id": self.me_id.clone().unwrap_or_default(), "display_name": self.user_name.clone().unwrap_or_default() },
        });
        if self.demo {
            return self.update(Message::Lib(Lib::Loaded(page, Ok((info, crate::demo::liked_entries())))));
        }
        let core = self.core.clone();
        Task::perform(async move { core.web.liked_tracks(PLAYLIST_MAX).await.map(|items| (info, items)).map_err(err) }, move |r| {
            Message::Lib(Lib::Loaded(page, r))
        })
    }

    /// The list of Liked Songs arrived: what is in it is liked, and nothing else.
    pub(super) fn liked_loaded(&mut self) -> Task<Message> {
        if self.demo {
            // The demo has no Spotify to remember what was saved before the list opened: replay it.
            let liked: Vec<String> = self.saving.known.iter().filter(|(_, v)| **v).map(|(u, _)| u.clone()).collect();
            let unliked: HashSet<String> = self.saving.known.iter().filter(|(_, v)| !**v).map(|(u, _)| u.clone()).collect();
            let shown: HashSet<String> = self.collections.get(&Page::Liked).map(|c| c.all.iter().map(|i| i.uri.clone()).collect()).unwrap_or_default();
            let missing: Vec<String> = liked.into_iter().filter(|u| !shown.contains(u)).collect();
            let extra = self.items_for(&missing);
            if let Some(c) = self.collections.get_mut(&Page::Liked) {
                c.take_out(|uri| unliked.contains(uri));
                c.put(0, extra);
            }
        }
        if let Some(c) = self.collections.get(&Page::Liked).filter(|c| c.error.is_none()) {
            let all: HashSet<&str> = c.all.iter().map(|i| i.uri.as_str()).collect();
            for (uri, liked) in self.saving.known.iter_mut() {
                *liked = all.contains(uri.as_str());
            }
            for uri in all {
                self.saving.known.insert(uri.to_string(), true);
            }
            self.saving.total = Some(c.all.len() as u64);
        }
        self.visible_covers(Page::Liked)
    }

    /// Saves songs to Liked Songs or removes them, everywhere at once: the add
    /// buttons, the list if it has loaded, its count, and Spotify.
    pub(super) fn set_liked(&mut self, items: Vec<Item>, save: bool, toast: bool) -> Task<Message> {
        let mut seen = HashSet::new();
        let items: Vec<Item> = items.into_iter().filter(|i| i.uri.starts_with("spotify:track:") && seen.insert(i.uri.clone())).collect();
        if items.is_empty() {
            return Task::none();
        }
        let changed = items.iter().filter(|i| self.is_liked(&i.uri) != Some(save)).count() as u64;
        for i in &items {
            self.saving.known.insert(i.uri.clone(), save);
        }
        if let Some(c) = self.collections.get_mut(&Page::Liked).filter(|c| !c.loading && c.error.is_none()) {
            if save {
                let new = items.iter().filter(|i| !c.all.iter().any(|x| x.uri == i.uri)).cloned().collect();
                c.put(0, new);
            } else {
                c.take_out(|uri| items.iter().any(|i| i.uri == uri));
            }
            self.saving.total = Some(c.all.len() as u64);
        } else if let Some(total) = &mut self.saving.total {
            *total = if save { total.saturating_add(changed) } else { total.saturating_sub(changed) };
        }
        let current = self.player.item.as_ref().is_some_and(|c| items.iter().any(|i| i.uri == c.uri));
        if current && self.motion_on() {
            self.motion.heart.value = 0.6;
            self.motion.heart.kick(9.0);
        }
        let msg = match (toast, save, items.len()) {
            (false, ..) => String::new(),
            (true, true, 1) => "Added to Liked Songs".to_string(),
            (true, true, n) => format!("Added {n} songs to Liked Songs"),
            (true, false, 1) => "Removed from Liked Songs".to_string(),
            (true, false, n) => format!("Removed {n} songs from Liked Songs"),
        };
        if self.demo {
            if !msg.is_empty() {
                self.toast(msg);
            }
            return Task::none();
        }
        let core = self.core.clone();
        let uris: Vec<String> = items.iter().map(|i| i.uri.clone()).collect();
        let ids: Vec<String> = uris.iter().map(|u| web::id_of(u).to_string()).collect();
        Task::perform(async move { core.web.library_set(Kind::Track, &ids, save).await.map(|_| msg).map_err(err) }, move |r| match r {
            Ok(msg) => Message::Lib(Lib::Applied(None, Ok(msg))),
            Err(e) => Message::Save(Save::LikedFailed(uris, e)),
        })
    }

    /// Asks which songs on screen are in Liked Songs, for their add buttons:
    /// one lookup at a time, each for the rows still unknown.
    pub(super) fn ask_liked(&mut self, page: Page) -> Task<Message> {
        if self.saving.asking || !(self.auth.web || self.demo) || self.saving.failed_at.is_some_and(|t| t.elapsed() < RETRY_AFTER) {
            return Task::none();
        }
        let Some(list) = self.list(page) else { return Task::none() };
        let mut seen = HashSet::new();
        let uris: Vec<String> = list.items[list.window()]
            .iter()
            .filter(|i| i.uri.starts_with("spotify:track:") && !self.saving.known.contains_key(&i.uri) && seen.insert(i.uri.as_str()))
            .take(ASK_AT_ONCE)
            .map(|i| i.uri.clone())
            .collect();
        if uris.is_empty() {
            return Task::none();
        }
        if self.demo {
            // The demo's liked songs are known from the start; the rest aren't liked.
            for uri in uris {
                self.saving.known.insert(uri, false);
            }
            return Task::none();
        }
        self.saving.asking = true;
        let core = self.core.clone();
        let ids: Vec<String> = uris.iter().map(|u| web::id_of(u).to_string()).collect();
        Task::perform(async move { core.web.library_has(Kind::Track, &ids).await.map_err(err) }, move |r| Message::Save(Save::Known(uris, r)))
    }

    /// Asks whether the song playing is in Liked Songs, for its heart.
    pub(super) fn ask_liked_now(&self) -> Task<Message> {
        let Some(uri) = self.player.item.as_ref().map(|i| i.uri.clone()).filter(|u| u.starts_with("spotify:track:") && !self.saving.known.contains_key(u)) else {
            return Task::none();
        };
        if self.demo || !self.auth.web {
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(
            async move {
                let id = web::id_of(&uri).to_string();
                let liked = super::library::in_library(&core, Kind::Track, id).await;
                if liked.is_none() {
                    // No answer isn't a no: ask again in a while.
                    tokio::time::sleep(RETRY_AFTER).await;
                }
                (uri, liked)
            },
            |(uri, liked)| Message::Save(Save::Now(uri, liked)),
        )
    }

    /// Opens the Save in picker for these songs, at `at`.
    pub(super) fn open_save_in(&mut self, items: Vec<Item>, at: Point) -> Task<Message> {
        let items: Vec<Item> = items.into_iter().filter(|i| !i.uri.is_empty()).collect();
        if items.is_empty() {
            return Task::none();
        }
        self.menu = None;
        let uris: Vec<String> = items.iter().map(|i| i.uri.clone()).collect();
        let liked = uris.iter().all(|u| u.starts_with("spotify:track:") && self.is_liked(u) == Some(true));
        let mut had = HashSet::new();
        let mut read = Vec::new();
        for p in self.editable_playlists() {
            match self.playlist_has(&p.id, p.snapshot.as_deref(), &uris) {
                Some(true) => {
                    had.insert(p.id.clone());
                }
                Some(false) => {}
                None => read.push((p.id.clone(), p.snapshot.clone())),
            }
        }
        let reading = read.iter().map(|r| r.0.clone()).collect();
        self.saving.picker = Some(Picker { items, at, filter: String::new(), liked, was_liked: liked, chosen: had.clone(), had, reading, creating: false });
        self.read_playlists(read)
    }

    /// Whether a playlist has all these songs: from its page when that is open,
    /// or from its songs read earlier while it hasn't changed since.
    fn playlist_has(&self, id: &str, snapshot: Option<&str>, uris: &[String]) -> Option<bool> {
        let open = Sid::new(id).and_then(|s| self.collections.get(&Page::Playlist(s))).filter(|c| !c.loading && c.error.is_none());
        if let Some(c) = open {
            return Some(uris.iter().all(|u| c.all.iter().any(|i| &i.uri == u)));
        }
        let songs = self.saving.songs.get(id)?;
        (songs.snapshot.as_deref() == snapshot).then(|| uris.iter().all(|u| songs.uris.contains(u)))
    }

    /// Reads playlists' songs for the picker, a few at a time.
    fn read_playlists(&mut self, list: Vec<(String, Option<String>)>) -> Task<Message> {
        if list.is_empty() {
            return Task::none();
        }
        if self.demo {
            let tasks: Vec<Task<Message>> = list
                .into_iter()
                .map(|(id, snapshot)| {
                    let (_, items) = crate::demo::collection(EntryKind::Playlist, &id);
                    let uris = items.iter().filter_map(|e| web::entry_track(e)["uri"].as_str().map(str::to_string)).collect();
                    Task::done(Message::Save(Save::Songs(id, snapshot, Ok(uris))))
                })
                .collect();
            return Task::batch(tasks);
        }
        let core = self.core.clone();
        let reads = futures::stream::iter(list)
            .map(move |(id, snapshot)| {
                let core = core.clone();
                async move {
                    let uris = core.web.playlist_items(&id, PLAYLIST_MAX).await.map_err(err).map(|items| {
                        items.iter().filter_map(|e| web::entry_track(e)["uri"].as_str().map(str::to_string)).collect()
                    });
                    (id, snapshot, uris)
                }
            })
            .buffer_unordered(READ_AT_ONCE);
        Task::run(reads, |(id, snapshot, uris)| Message::Save(Save::Songs(id, snapshot, uris)))
    }

    /// Songs were added to a playlist here: its known songs follow.
    pub(super) fn songs_added(&mut self, id: &str, uris: &[String]) {
        if let Some(s) = self.saving.songs.get_mut(id) {
            s.uris.extend(uris.iter().cloned());
        }
    }

    /// Songs were removed from a playlist here: its known songs follow.
    pub(super) fn songs_removed(&mut self, id: &str, uris: &[String]) {
        if let Some(s) = self.saving.songs.get_mut(id) {
            for u in uris {
                s.uris.remove(u);
            }
        }
    }

    /// Removes songs from a playlist without a toast of its own.
    fn remove_quietly(&mut self, id: &str, uris: &[String]) -> Task<Message> {
        let Some(sid) = Sid::new(id) else { return Task::none() };
        let page = Page::Playlist(sid);
        let mut snapshot = None;
        if let Some(c) = self.collections.get_mut(&page) {
            c.take_out(|uri| uris.iter().any(|u| u == uri));
            snapshot = c.snapshot.clone();
        }
        self.songs_removed(id, uris);
        if self.demo {
            return Task::none();
        }
        let core = self.core.clone();
        let (id, uris) = (id.to_string(), uris.to_vec());
        Task::perform(async move { core.web.remove_from_playlist(&id, &uris, snapshot.as_deref()).await.map(|_| String::new()).map_err(err) }, move |r| {
            let failed = r.is_err();
            Message::Lib(Lib::Applied(failed.then_some(page), r))
        })
    }

    /// Done: applies what changed in the picker, with one toast for all of it.
    fn apply_picker(&mut self, p: Picker) -> Task<Message> {
        let mut tasks = Vec::new();
        let liked = (p.can_like() && p.liked != p.was_liked).then_some(p.liked);
        if let Some(save) = liked {
            tasks.push(self.set_liked(p.items.clone(), save, false));
        }
        let name = |app: &App, id: &str| app.library.playlists().iter().find(|e| e.id == id).map(|e| e.name.clone()).unwrap_or_else(|| "a playlist".into());
        let uris: Vec<String> = p.items.iter().map(|i| i.uri.clone()).collect();
        let (mut added, mut removed) = (Vec::new(), Vec::new());
        let mut adds: Vec<&String> = p.chosen.difference(&p.had).collect();
        adds.sort();
        for id in adds {
            if let Some(sid) = Sid::new(id) {
                added.push(name(self, id));
                tasks.push(self.add_to_playlist(Page::Playlist(sid), p.items.clone(), None, false));
            }
        }
        let mut removes: Vec<&String> = p.had.difference(&p.chosen).collect();
        removes.sort();
        for id in removes {
            removed.push(name(self, id));
            tasks.push(self.remove_quietly(id, &uris));
        }
        if let Some(msg) = summary(liked, &added, &removed) {
            self.toast(msg);
        }
        Task::batch(tasks)
    }

    pub(super) fn save_update(&mut self, msg: Save) -> Task<Message> {
        match msg {
            Save::Button(item, at) => {
                // Not saved yet: the add button saves it. Saved: it opens the picker.
                if item.uri.starts_with("spotify:track:") && self.is_liked(&item.uri) != Some(true) {
                    return self.set_liked(vec![item], true, true);
                }
                return self.open_save_in(vec![item], at);
            }
            Save::Current(at) => {
                let Some(item) = self.player.item.clone() else { return Task::none() };
                return self.save_update(Save::Button(item, at));
            }
            Save::Close => self.saving.picker = None,
            Save::Filter(f) => {
                if let Some(p) = &mut self.saving.picker {
                    p.filter = f;
                }
            }
            Save::ToggleLiked => {
                if let Some(p) = self.saving.picker.as_mut().filter(|p| p.can_like()) {
                    p.liked = !p.liked;
                }
            }
            Save::Toggle(id) => {
                if let Some(p) = self.saving.picker.as_mut().filter(|p| !p.reading.contains(&id)) {
                    if !p.chosen.remove(&id) {
                        p.chosen.insert(id);
                    }
                }
            }
            Save::Songs(id, snapshot, r) => match r {
                Ok(uris) => {
                    let uris: HashSet<String> = uris.into_iter().collect();
                    if let Some(p) = &mut self.saving.picker {
                        if p.reading.remove(&id) && p.items.iter().all(|i| uris.contains(&i.uri)) {
                            p.had.insert(id.clone());
                            p.chosen.insert(id.clone());
                        }
                    }
                    self.saving.songs.insert(id, Songs { snapshot, uris });
                }
                Err(e) => {
                    log::debug!("reading playlist {id} for the picker: {e}");
                    if let Some(p) = &mut self.saving.picker {
                        p.reading.remove(&id);
                    }
                }
            },
            Save::Done => {
                if let Some(p) = self.saving.picker.take() {
                    return self.apply_picker(p);
                }
            }
            Save::New => {
                let Some(p) = self.saving.picker.as_mut().filter(|p| !p.creating) else { return Task::none() };
                // Spotify names a playlist made from a song after the song.
                let name = p.items.first().map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "New playlist".into());
                if self.demo {
                    let n = self.library.playlists().len() + 1;
                    let v = json!({ "id": format!("demonew{n:015}"), "uri": "", "name": name, "owner": { "id": "demo", "display_name": "Demo" }, "images": [] });
                    return self.save_update(Save::Created(Ok(v)));
                }
                let Some(me) = self.me_id.clone() else {
                    self.toast("Still loading your account, try again in a moment.");
                    return Task::none();
                };
                p.creating = true;
                let core = self.core.clone();
                return Task::perform(async move { core.web.create_playlist(&me, &name, "", false).await.map_err(err) }, |r| Message::Save(Save::Created(r)));
            }
            Save::Created(r) => match r {
                Ok(v) => {
                    let Some(entry) = super::library::Entry::from_playlist(&v) else { return Task::none() };
                    let (id, snapshot) = (entry.id.clone(), entry.snapshot.clone());
                    self.library.lists[0].insert(0, entry);
                    self.library.refresh();
                    // The new playlist starts empty, so it is known: its songs are what is added now.
                    self.saving.songs.insert(id.clone(), Songs { snapshot, uris: HashSet::new() });
                    let mut tasks = vec![self.entry_covers()];
                    if let Some(mut p) = self.saving.picker.take() {
                        p.chosen.insert(id);
                        tasks.push(self.apply_picker(p));
                    }
                    return Task::batch(tasks);
                }
                Err(e) => {
                    if let Some(p) = &mut self.saving.picker {
                        p.creating = false;
                    }
                    self.toast(format!("Couldn't create the playlist: {e}"));
                }
            },
            Save::Known(uris, r) => {
                self.saving.asking = false;
                match r {
                    Ok(flags) => {
                        for (uri, liked) in uris.into_iter().zip(flags) {
                            // What you clicked meanwhile counts for more than the answer.
                            self.saving.known.entry(uri).or_insert(liked);
                        }
                        // Rows may have scrolled into view meanwhile.
                        return self.ask_liked(self.page);
                    }
                    Err(e) => {
                        log::debug!("asking which songs are liked: {e}");
                        self.saving.failed_at = Some(Instant::now());
                    }
                }
            }
            Save::Now(uri, Some(liked)) => {
                self.saving.known.entry(uri).or_insert(liked);
            }
            // Another song has asked for itself by now.
            Save::Now(uri, None) if self.player.item.as_ref().is_some_and(|i| i.uri == uri) => return self.ask_liked_now(),
            Save::Now(_, None) => {}
            Save::LikedTotal(r) => match r {
                Ok(n) if !self.collections.contains_key(&Page::Liked) => self.saving.total = Some(n),
                Ok(_) => {}
                Err(e) => log::debug!("counting Liked Songs: {e}"),
            },
            Save::LikedFailed(uris, e) => {
                // Spotify didn't take it: forget what was assumed and read the list again.
                for uri in &uris {
                    self.saving.known.remove(uri);
                }
                self.toast(e);
                return self.update(Message::Lib(Lib::Refresh(Page::Liked)));
            }
        }
        Task::none()
    }
}

/// One toast for everything Done changed: "Added to Liked Songs and Road Trip".
fn summary(liked: Option<bool>, added: &[String], removed: &[String]) -> Option<String> {
    let mut adds: Vec<&str> = Vec::new();
    let mut removes: Vec<&str> = Vec::new();
    match liked {
        Some(true) => adds.push("Liked Songs"),
        Some(false) => removes.push("Liked Songs"),
        None => {}
    }
    adds.extend(added.iter().map(String::as_str));
    removes.extend(removed.iter().map(String::as_str));
    let names = |list: &[&str]| match list {
        [one] => one.to_string(),
        [a, b] => format!("{a} and {b}"),
        [first, rest @ ..] => format!("{first} and {} more", rest.len()),
        [] => String::new(),
    };
    match (adds.is_empty(), removes.is_empty()) {
        (true, true) => None,
        (false, true) => Some(format!("Added to {}", names(&adds))),
        (true, false) => Some(format!("Removed from {}", names(&removes))),
        (false, false) => Some(format!("Added to {}, removed from {}", names(&adds), names(&removes))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_toast_says_what_done_changed() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(summary(None, &[], &[]), None);
        assert_eq!(summary(Some(true), &[], &[]).as_deref(), Some("Added to Liked Songs"));
        assert_eq!(summary(None, &s(&["Road Trip"]), &[]).as_deref(), Some("Added to Road Trip"));
        assert_eq!(summary(Some(true), &s(&["Road Trip"]), &[]).as_deref(), Some("Added to Liked Songs and Road Trip"));
        assert_eq!(summary(None, &s(&["A", "B", "C"]), &[]).as_deref(), Some("Added to A and 2 more"));
        assert_eq!(summary(Some(false), &[], &s(&["Gym"])).as_deref(), Some("Removed from Liked Songs and Gym"));
        assert_eq!(summary(None, &s(&["A"]), &s(&["B"])).as_deref(), Some("Added to A, removed from B"));
    }

    #[test]
    fn the_picker_knows_when_done_changes_something() {
        let song = Item { uri: "spotify:track:abc".into(), ..Item::default() };
        let mut p = Picker {
            items: vec![song],
            at: Point::ORIGIN,
            filter: String::new(),
            liked: true,
            was_liked: true,
            chosen: HashSet::from(["p1".to_string()]),
            had: HashSet::from(["p1".to_string()]),
            reading: HashSet::new(),
            creating: false,
        };
        assert!(p.can_like());
        assert!(!p.changed());
        p.chosen.insert("p2".into());
        assert!(p.changed());
        p.chosen.remove("p2");
        p.liked = false;
        assert!(p.changed());
        p.items[0].uri = "spotify:episode:abc".into();
        assert!(!p.can_like(), "episodes don't go in Liked Songs");
    }
}
