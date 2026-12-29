//! The right-click menu: what was right-clicked, and what its entries do.
//! `view/menu.rs` draws it.
use super::library::{Entry, EntryKind, Lib, Payload, Target};
use super::panel::Pnl;
use super::{err, App, Message, Page, Sid};
use iced::{Point, Task};
use spotidwid_core::queue::{Item, List};
use spotidwid_core::{web, Transport};

/// What was right-clicked.
#[derive(Debug, Clone)]
pub enum On {
    /// A row of a page's list of songs.
    Row(Page, usize),
    /// A row of the queue.
    Queue(List, usize),
    /// The song playing, in the player bar or at the top of the queue.
    Playing,
    /// A playlist, an album, an artist or a podcast.
    Entry(Entry),
}

#[derive(Debug)]
pub struct Menu {
    pub on: On,
    /// The song or episode, as it was when the menu opened (none for an entry).
    pub item: Option<Item>,
    pub at: Point,
}

#[derive(Debug, Clone)]
pub enum Act {
    Play,
    /// A playlist or an album, shuffled.
    Shuffle,
    PlayNext,
    AddToQueue,
    /// Add to playlist: the Save in picker, where the menu was.
    SaveIn,
    Like(bool),
    SaveEpisode(bool),
    RemoveFromPlaylist,
    RemoveFromQueue,
    /// Keep a playlist, an album, an artist or a podcast in Your Library, or not.
    Keep(bool),
    Edit,
    /// Keep a playlist at the top of the library, or not.
    Pin(bool),
    Go(Page),
    CopyLink,
}

#[derive(Debug, Clone)]
pub enum Mnu {
    Open(On, Point),
    Close,
    Act(Act),
}

impl From<Mnu> for Message {
    fn from(m: Mnu) -> Self {
        Message::Menu(m)
    }
}

impl Entry {
    fn uri(&self) -> String {
        format!("spotify:{}:{}", self.kind.api().as_str(), self.id)
    }
}

impl App {
    /// Whether an entry is in Your Library (none: that list hasn't loaded).
    pub fn kept(&self, e: &Entry) -> Option<bool> {
        let list = &self.library.lists[e.kind.tab()];
        let there = list.iter().any(|x| x.id == e.id);
        (there || self.library.loaded[e.kind.tab()]).then_some(there)
    }

    pub(super) fn menu_update(&mut self, message: Mnu) -> Task<Message> {
        match message {
            Mnu::Open(on, at) => {
                let item = match &on {
                    On::Row(page, index) => {
                        let Some(list) = self.list_mut(*page) else { return Task::none() };
                        list.selected = Some(*index);
                        list.items.get(*index).cloned()
                    }
                    On::Queue(list, index) => self.queue_list(*list).get(*index).cloned(),
                    On::Playing => self.player.item.clone(),
                    On::Entry(_) => None,
                };
                if item.is_some() || matches!(on, On::Entry(_)) {
                    self.menu = Some(Menu { on, item, at });
                }
                Task::none()
            }
            Mnu::Close => {
                self.menu = None;
                Task::none()
            }
            Mnu::Act(act) => {
                let Some(menu) = self.menu.take() else { return Task::none() };
                match (menu.on, menu.item) {
                    (On::Entry(entry), _) => self.act_on_entry(entry, act),
                    (on, Some(item)) => self.act_on_item(on, item, menu.at, act),
                    _ => Task::none(),
                }
            }
        }
    }

    fn queue_list(&self, list: List) -> &[Item] {
        match list {
            List::Queue => &self.queue.queue,
            List::Context => &self.queue.upcoming,
        }
    }

    fn act_on_item(&mut self, on: On, item: Item, at: Point, act: Act) -> Task<Message> {
        let in_queue = match on {
            On::Queue(list, index) => find(self.queue_list(list), index, &item).map(|index| (list, index)),
            _ => None,
        };
        match act {
            Act::Play => match (on, in_queue) {
                // New search results may have moved it, or taken it away.
                (On::Row(page, index), _) => match self.list(page).and_then(|l| find(&l.items, index, &item)) {
                    Some(index) => self.play_list(page, index),
                    None => self.play_items(vec![item], 0, None, None),
                },
                (_, Some((list, index))) => self.update(Pnl::Jump(list, index).into()),
                (On::Playing, _) => self.update(Message::Transport(Transport::Toggle)),
                _ => Task::none(),
            },
            Act::PlayNext | Act::AddToQueue => {
                let next = matches!(act, Act::PlayNext);
                if let (true, Some((list, index)), true) = (next, in_queue, self.queue_editable()) {
                    // It is in the queue already: it moves to the front.
                    let payload = Payload::Queue { list, index, uri: item.uri, label: item.name };
                    return self.queue_drop(payload, Target::Queue(List::Queue, 0));
                }
                if let Some(task) = self.remote_queue_add(vec![item.uri.clone()], next) {
                    return task;
                }
                let what = if next { "Plays next" } else { "Added to queue" }.to_string();
                if self.demo {
                    self.toast(what);
                    return Task::none();
                }
                let core = self.core.clone();
                Task::perform(async move { core.queue_add(vec![item], next).await.map(|_| what).map_err(err) }, |r| Lib::Applied(None, r).into())
            }
            Act::SaveIn => self.open_save_in(vec![item], at),
            Act::Like(save) => self.set_liked(vec![item], save, true),
            Act::SaveEpisode(save) => self.save_episode(&item, save),
            Act::RemoveFromPlaylist => match on {
                On::Row(page, _) => self.remove_song(page, &item.uri),
                _ => Task::none(),
            },
            Act::RemoveFromQueue => match in_queue {
                Some((list, index)) => self.update(Pnl::Remove(list, index).into()),
                None => Task::none(),
            },
            Act::Go(page) => self.go(page, true),
            Act::CopyLink => self.update(Lib::CopyLink(web::open_url_of(&item.uri)).into()),
            Act::Shuffle | Act::Keep(_) | Act::Pin(_) | Act::Edit => Task::none(),
        }
    }

    fn act_on_entry(&mut self, entry: Entry, act: Act) -> Task<Message> {
        match act {
            Act::Play => self.update(Lib::PlayCollection(entry.kind, entry.id, false).into()),
            Act::Shuffle => self.update(Lib::PlayCollection(entry.kind, entry.id, true).into()),
            Act::PlayNext | Act::AddToQueue => {
                let end = self.queue.queue.len();
                match entry.payload() {
                    Some(payload) => self.queue_drop(payload, Target::Queue(List::Queue, if matches!(act, Act::PlayNext) { 0 } else { end })),
                    None => Task::none(),
                }
            }
            Act::Keep(keep) => self.keep(entry, keep),
            Act::Pin(on) => self.pin(entry.id, on),
            Act::Edit => match entry.page() {
                Some(page) => {
                    let go = self.go(page, true);
                    Task::batch([go, self.update(Lib::Edit(page).into())])
                }
                None => Task::none(),
            },
            Act::Go(page) => self.go(page, true),
            Act::CopyLink => self.update(Lib::CopyLink(web::open_url_of(&entry.uri())).into()),
            _ => Task::none(),
        }
    }

    /// Takes a song out of a playlist's page and the playlist itself.
    fn remove_song(&mut self, page: Page, uri: &str) -> Task<Message> {
        let Some(c) = self.collections.get_mut(&page) else { return Task::none() };
        // Spotify removes every copy of the song; mirror that.
        c.take_out(|u| u == uri);
        let done = format!("Removed from {}", c.name);
        let (id, snapshot, uri) = (c.id.clone(), c.snapshot.clone(), uri.to_string());
        self.songs_removed(&id, std::slice::from_ref(&uri));
        if self.demo {
            self.toast(done);
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.web.remove_from_playlist(&id, &[uri], snapshot.as_deref()).await.map(|_| done).map_err(err) }, move |r| {
            // A new snapshot comes with a reload either way.
            Lib::Applied(Some(page), r).into()
        })
    }

    /// Saves an entry to Your Library, or takes it out.
    fn keep(&mut self, entry: Entry, keep: bool) -> Task<Message> {
        let (kind, id) = (entry.kind, entry.id.clone());
        let page = entry.page();
        let list = &mut self.library.lists[kind.tab()];
        list.retain(|e| e.id != id);
        if keep {
            list.insert(0, entry);
        }
        self.library.refresh();
        // Its page shows a tick, or a plus.
        if let Some(c) = page.and_then(|p| self.collections.get_mut(&p)) {
            c.saved = keep;
        }
        let done = if keep { "Saved to Your Library" } else { "Removed from Your Library" }.to_string();
        if self.demo {
            self.toast(done);
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.web.library_set(kind.api(), &[id], keep).await.map(|_| done).map_err(err) }, |r| Lib::Applied(None, r).into())
    }

}

/// Where `item` is in `list` now: it was at `index` when the menu opened, and
/// the list may have changed since.
fn find(list: &[Item], index: usize, item: &Item) -> Option<usize> {
    let same = |i: &Item| i.uid == item.uid && i.uri == item.uri;
    if list.get(index).is_some_and(same) {
        return Some(index);
    }
    list.iter().position(same)
}

/// The pages a song leads to, except the one the menu was opened on: its
/// artists (three at most), its podcast, its album.
pub fn leads_to(on: &On, item: &Item) -> Vec<(EntryKind, String, Page)> {
    let here = match on {
        On::Row(page, _) => Some(*page),
        _ => None,
    };
    let mut pages: Vec<(EntryKind, String, Page)> = Vec::new();
    let one = item.artists.len() == 1;
    for artist in item.artists.iter().take(3) {
        if let Some(id) = Sid::new(&artist.id) {
            pages.push((EntryKind::Artist, if one { "Go to artist".into() } else { format!("Go to {}", artist.name) }, Page::Artist(id)));
        }
    }
    if let Some(id) = item.show.as_ref().and_then(|s| Sid::new(&s.id)) {
        pages.push((EntryKind::Show, "Go to podcast".into(), Page::Show(id)));
    }
    if let Some(id) = item.album.as_ref().and_then(|a| Sid::new(&a.id)) {
        pages.push((EntryKind::Album, "Go to album".into(), Page::Album(id)));
    }
    pages.retain(|(_, _, page)| here != Some(*page));
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use spotidwid_core::queue::Named;

    fn named(id: &str, name: &str) -> Named {
        Named { id: id.into(), name: name.into() }
    }

    #[test]
    fn a_song_leads_to_its_artists_and_album_but_not_to_where_you_are() {
        let mut song = Item { uri: "spotify:track:s1".into(), artists: vec![named("a1", "Mira Vale")], album: Some(named("b1", "Tidewater")), ..Item::default() };
        let labels = |on: &On, item: &Item| leads_to(on, item).into_iter().map(|(_, label, _)| label).collect::<Vec<_>>();
        assert_eq!(labels(&On::Playing, &song), ["Go to artist", "Go to album"]);
        // On the album's own page, only the artist.
        let album = Page::Album(Sid::new("b1").unwrap());
        assert_eq!(labels(&On::Row(album, 3), &song), ["Go to artist"]);
        // Several artists go by name, and only the first three.
        song.artists = ["A", "B", "C", "D"].iter().map(|n| named(&n.to_lowercase(), n)).collect();
        assert_eq!(labels(&On::Playing, &song), ["Go to A", "Go to B", "Go to C", "Go to album"]);
        // A local file has no ids to go to.
        song.artists = vec![named("", "Someone")];
        song.album = None;
        assert!(labels(&On::Playing, &song).is_empty());
        let episode = Item { uri: "spotify:episode:e1".into(), show: Some(named("p1", "Deep Talk")), ..Item::default() };
        assert_eq!(labels(&On::Playing, &episode), ["Go to podcast"]);
    }

    #[test]
    fn a_queued_song_is_found_after_the_queue_moves_on() {
        let song = |uid| Item { uid, uri: "spotify:track:same".into(), ..Item::default() };
        let list = [song(4), song(5), song(6)];
        assert_eq!(find(&list, 1, &song(5)), Some(1));
        // The song before it was played: everything is one place further up,
        // and the same song queued twice is still told apart.
        assert_eq!(find(&list[1..], 1, &song(5)), Some(0));
        // It has been played itself.
        assert_eq!(find(&list[2..], 0, &song(5)), None);
    }
}
