//! Your Library, Search, playlist and album pages with
//! full playlist editing, drag and drop onto playlists, and the row menu.
//!
//! Everything here follows the same efficiency rules as the rest of the app:
//! lists are virtualised, covers load only for the rows on screen, search
//! waits for typing to pause, and the global pointer listener for drag and
//! drop exists only while something is being dragged.
use super::{err, glide, App, Message, Page, Sid, TrackList};
use super::shown::{lines, Cells, LibLook, LibView, Line};
use crate::prefs::Prefs;
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::{Point, Task};
use serde_json::{json, Value};
use spotidwid_core::queue::{Item, List};
use spotidwid_core::web::{self, img, to_item, Kind};
use spotidwid_core::folders::Mark;
use std::collections::HashSet;
use std::time::Duration;

/// A window of 1100 px or less with a panel open beside the page has no room
/// for the sidebar's names.
fn sidebar_crowded(prefs: &Prefs, window_width: f32, full: bool) -> bool {
    !full && prefs.panel.is_some() && window_width <= 1100.0
}

/// Where the sidebar folds to icons and covers: the setting, or a window
/// without room for more.
pub fn sidebar_folds(prefs: &Prefs, window_width: f32, full: bool) -> bool {
    prefs.sidebar_collapsed || sidebar_crowded(prefs, window_width, full)
}

/// Rows in Your Library, the sidebar and search result lists.
pub const ENTRY_HEIGHT: f32 = 56.0;
/// Sidebar rows when Your Library is collapsed: a 48 px cover each.
pub const SIDEBAR_ROW_NARROW: f32 = 56.0;

// --- Entries: playlists, albums, artists, podcasts ---------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Playlist,
    Album,
    Artist,
    Show,
}

impl EntryKind {
    /// The same kind to Spotify's Web API.
    pub fn api(self) -> Kind {
        match self {
            EntryKind::Playlist => Kind::Playlist,
            EntryKind::Album => Kind::Album,
            EntryKind::Artist => Kind::Artist,
            EntryKind::Show => Kind::Show,
        }
    }
    /// The tab of Your Library that lists it (an index into `Library::lists`).
    pub fn tab(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub kind: EntryKind,
    pub id: String,
    pub name: String,
    /// The second line: "By Ana", "Album · Mira Vale", "Artist".
    pub sub: String,
    pub creator: String,
    /// A cover around 300 px; rows use the 64 px thumbnail of it.
    pub image: Option<String>,
    pub owner_id: Option<String>,
    pub collaborative: bool,
    /// A playlist's version: its songs are the same while it is.
    pub snapshot: Option<String>,
}

impl Entry {
    pub fn from_playlist(p: &Value) -> Option<Entry> {
        let owner = p["owner"]["display_name"].as_str().or(p["owner"]["id"].as_str()).unwrap_or_default().to_string();
        Some(Entry {
            kind: EntryKind::Playlist,
            id: p["id"].as_str()?.to_string(),
            name: p["name"].as_str().unwrap_or("Untitled").to_string(),
            sub: format!("Playlist · {owner}"),
            creator: owner,
            image: img(&p["images"], 300),
            owner_id: p["owner"]["id"].as_str().map(str::to_string),
            collaborative: p["collaborative"].as_bool().unwrap_or(false),
            snapshot: p["snapshot_id"].as_str().map(str::to_string),
        })
    }
    pub fn from_album(a: &Value) -> Option<Entry> {
        let artists = names(&a["artists"]);
        Some(Entry {
            kind: EntryKind::Album,
            id: a["id"].as_str()?.to_string(),
            name: a["name"].as_str().unwrap_or_default().to_string(),
            sub: format!("Album · {artists}"),
            creator: a["artists"][0]["name"].as_str().unwrap_or_default().to_string(),
            image: img(&a["images"], 300),
            owner_id: None,
            collaborative: false,
            snapshot: None,
        })
    }
    pub fn from_artist(a: &Value) -> Option<Entry> {
        let name = a["name"].as_str().unwrap_or_default().to_string();
        Some(Entry {
            kind: EntryKind::Artist,
            id: a["id"].as_str()?.to_string(),
            sub: "Artist".into(),
            creator: name.clone(),
            name,
            image: img(&a["images"], 300),
            owner_id: None,
            collaborative: false,
            snapshot: None,
        })
    }
    pub fn from_show(s: &Value) -> Option<Entry> {
        let publisher = s["publisher"].as_str().unwrap_or_default().to_string();
        Some(Entry {
            kind: EntryKind::Show,
            id: s["id"].as_str()?.to_string(),
            name: s["name"].as_str().unwrap_or_default().to_string(),
            sub: format!("Podcast · {publisher}"),
            creator: publisher,
            image: img(&s["images"], 300),
            owner_id: None,
            collaborative: false,
            snapshot: None,
        })
    }
    pub fn thumb(&self) -> Option<String> {
        self.image.as_deref().map(crate::covers::thumb_url)
    }
    /// The page this entry opens.
    pub fn page(&self) -> Option<Page> {
        let id = Sid::new(&self.id)?;
        match self.kind {
            EntryKind::Playlist => Some(Page::Playlist(id)),
            EntryKind::Album => Some(Page::Album(id)),
            EntryKind::Artist => Some(Page::Artist(id)),
            EntryKind::Show => Some(Page::Show(id)),
        }
    }
    pub fn payload(&self) -> Option<Payload> {
        matches!(self.kind, EntryKind::Playlist | EntryKind::Album)
            .then(|| Payload::Collection { kind: self.kind, id: self.id.clone(), name: self.name.clone() })
    }
}

fn names(artists: &Value) -> String {
    artists.as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}

/// Scroll state of a virtualised list of fixed-height rows.
#[derive(Debug, Default, Clone, Copy)]
pub struct Rows {
    pub offset: f32,
    pub height: f32,
}

impl Rows {
    pub fn window(&self, len: usize, row: f32) -> std::ops::Range<usize> {
        let first = (self.offset / row).floor().max(0.0) as usize;
        let count = (self.height.max(600.0) / row).ceil() as usize + 8;
        let start = first.saturating_sub(4).min(len);
        start..(start + count).min(len)
    }
}

// --- Your Library ------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibTab {
    Playlists,
    Albums,
    Artists,
    Podcasts,
}

impl LibTab {
    pub const ALL: [LibTab; 4] = [LibTab::Playlists, LibTab::Albums, LibTab::Artists, LibTab::Podcasts];
    pub fn label(self) -> &'static str {
        match self {
            LibTab::Playlists => "Playlists",
            LibTab::Albums => "Albums",
            LibTab::Artists => "Artists",
            LibTab::Podcasts => "Podcasts",
        }
    }
    fn index(self) -> usize {
        LibTab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LibSort {
    #[default]
    Recent,
    Alpha,
    Creator,
}

impl LibSort {
    pub const ALL: [LibSort; 3] = [LibSort::Recent, LibSort::Alpha, LibSort::Creator];
    pub fn label(self) -> &'static str {
        match self {
            LibSort::Recent => "Recent",
            LibSort::Alpha => "A–Z",
            LibSort::Creator => "Creator",
        }
    }
}

#[derive(Debug)]
pub struct Library {
    pub lists: [Vec<Entry>; 4],
    pub loaded: [bool; 4],
    pub loading: bool,
    pub tab: LibTab,
    pub filter: String,
    /// What the page lists, filtered and sorted, and what the sidebar does.
    /// Rebuilt on change, not on every frame.
    pub shown: Vec<Line>,
    pub side: Vec<Line>,
    /// How both show it, the folders the playlists are in, which of those are
    /// open, and the playlists pinned: as in the preferences.
    pub look: LibLook,
    pub side_look: LibLook,
    pub marks: Vec<Mark>,
    pub open: HashSet<String>,
    pub pins: Vec<String>,
    /// The sidebar shows how it can be changed.
    pub side_choices: bool,
    pub rows: Rows,
    pub sidebar: Rows,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            lists: Default::default(),
            loaded: [false; 4],
            loading: false,
            tab: LibTab::Playlists,
            filter: String::new(),
            shown: vec![Line::Liked],
            side: vec![Line::Liked],
            look: LibLook::default(),
            side_look: LibLook::default(),
            marks: Vec::new(),
            open: HashSet::new(),
            pins: Vec::new(),
            side_choices: false,
            rows: Rows::default(),
            sidebar: Rows::default(),
        }
    }
}

impl Library {
    pub fn new(prefs: &Prefs) -> Self {
        let mut library = Self {
            look: prefs.library_look,
            side_look: prefs.sidebar_look,
            marks: prefs.folders.clone(),
            open: prefs.folders_open.iter().cloned().collect(),
            pins: prefs.pins.clone(),
            ..Self::default()
        };
        library.refresh();
        library
    }
    pub fn playlists(&self) -> &[Entry] {
        &self.lists[0]
    }
    pub fn current(&self) -> &[Entry] {
        &self.lists[self.tab.index()]
    }
    pub(crate) fn refresh(&mut self) {
        self.side = lines(&self.lists[0], &self.marks, &self.pins, &self.open, self.side_look.sort);
        let sort = self.look.sort;
        if self.tab == LibTab::Playlists && self.filter.trim().is_empty() {
            self.shown = lines(&self.lists[0], &self.marks, &self.pins, &self.open, sort);
            return;
        }
        let list = &self.lists[self.tab.index()];
        let f = self.filter.trim().to_lowercase();
        let mut shown: Vec<usize> = (0..list.len()).filter(|&i| f.is_empty() || format!("{} {}", list[i].name, list[i].sub).to_lowercase().contains(&f)).collect();
        match sort {
            LibSort::Recent => {}
            LibSort::Alpha => shown.sort_by_key(|&i| list[i].name.to_lowercase()),
            LibSort::Creator => shown.sort_by_key(|&i| (list[i].creator.to_lowercase(), list[i].name.to_lowercase())),
        }
        let pinned = |i: usize| self.tab == LibTab::Playlists && self.pins.contains(&list[i].id);
        self.shown = shown.into_iter().map(|at| Line::Entry { at, depth: 0, pinned: pinned(at) }).collect();
    }
}

// --- Search --------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchTab {
    All,
    Songs,
    Artists,
    Albums,
    Playlists,
    Podcasts,
}

impl SearchTab {
    pub const ALL: [SearchTab; 6] = [SearchTab::All, SearchTab::Songs, SearchTab::Artists, SearchTab::Albums, SearchTab::Playlists, SearchTab::Podcasts];
    pub fn label(self) -> &'static str {
        match self {
            SearchTab::All => "All",
            SearchTab::Songs => "Songs",
            SearchTab::Artists => "Artists",
            SearchTab::Albums => "Albums",
            SearchTab::Playlists => "Playlists",
            SearchTab::Podcasts => "Podcasts",
        }
    }
    fn types(self) -> &'static str {
        match self {
            SearchTab::All => "track,artist,album,playlist,show",
            SearchTab::Songs => "track",
            SearchTab::Artists => "artist",
            SearchTab::Albums => "album",
            SearchTab::Playlists => "playlist",
            SearchTab::Podcasts => "show",
        }
    }
}

#[derive(Debug)]
pub struct Search {
    pub query: String,
    pub tab: SearchTab,
    pub seq: u64,
    pub loading: bool,
    pub error: Option<String>,
    /// What the results are for (they stay up while the next search runs).
    pub shown_query: String,
    pub songs: TrackList,
    pub artists: Vec<Entry>,
    pub albums: Vec<Entry>,
    pub playlists: Vec<Entry>,
    pub shows: Vec<Entry>,
    pub rows: Rows,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            query: String::new(),
            tab: SearchTab::All,
            seq: 0,
            loading: false,
            error: None,
            shown_query: String::new(),
            songs: TrackList::default(),
            artists: Vec::new(),
            albums: Vec::new(),
            playlists: Vec::new(),
            shows: Vec::new(),
            rows: Rows::default(),
        }
    }
}

impl Search {
    pub fn entries(&self, tab: SearchTab) -> &[Entry] {
        match tab {
            SearchTab::Artists => &self.artists,
            SearchTab::Albums => &self.albums,
            SearchTab::Playlists => &self.playlists,
            SearchTab::Podcasts => &self.shows,
            _ => &[],
        }
    }
    pub fn input_id() -> iced::widget::Id {
        iced::widget::Id::new("search-input")
    }
}

// --- Playlist and album pages ------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackSort {
    Custom,
    Title,
    Artist,
    Album,
    Added,
    Duration,
}

impl TrackSort {
    pub const ALL: [TrackSort; 6] = [TrackSort::Custom, TrackSort::Title, TrackSort::Artist, TrackSort::Album, TrackSort::Added, TrackSort::Duration];
    /// Liked Songs has no order of its own: newest first, as Spotify keeps it.
    pub const LIKED: [TrackSort; 5] = [TrackSort::Added, TrackSort::Title, TrackSort::Artist, TrackSort::Album, TrackSort::Duration];
    pub fn label(self) -> &'static str {
        match self {
            TrackSort::Custom => "Custom order",
            TrackSort::Title => "Title",
            TrackSort::Artist => "Artist",
            TrackSort::Album => "Album",
            TrackSort::Added => "Date added",
            TrackSort::Duration => "Duration",
        }
    }
}

impl std::fmt::Display for TrackSort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Default)]
pub struct Finder {
    pub query: String,
    pub seq: u64,
    pub results: Vec<Item>,
}

#[derive(Debug)]
pub struct Collection {
    pub kind: EntryKind,
    pub id: String,
    pub uri: String,
    pub name: String,
    pub description: String,
    pub owner: String,
    pub owner_id: Option<String>,
    /// An album's artists, each with a page of their own.
    pub artists: Vec<spotidwid_core::queue::Named>,
    pub image: Option<String>,
    pub public: bool,
    pub collaborative: bool,
    pub snapshot: Option<String>,
    pub followers: u64,
    pub year: String,
    /// Spotify's album_type: "album", "single" or "compilation".
    pub album_type: String,
    /// Every song, in playlist order; `list.items` is what is shown.
    pub all: Vec<Item>,
    pub added: Vec<String>,
    /// The entries this page can't show (local files, songs that are gone), as
    /// their places in the playlist: Spotify counts them.
    pub hidden: Vec<usize>,
    pub list: TrackList,
    pub filter: String,
    pub sort: TrackSort,
    pub loading: bool,
    pub error: Option<String>,
    /// In Your Library (followed playlist or saved album).
    pub saved: bool,
    /// Spotify has said whether an album is saved.
    pub saved_known: bool,
    pub finder: Option<Finder>,
    /// Songs to add, once the end of the list has come near.
    pub more: Option<super::similar::More>,
    /// Liked Songs, shown and edited like a playlist of yours, saved through
    /// the library rather than playlist calls.
    pub liked: bool,
    /// Details saved while it was still loading: newer than what is on its way.
    edited: Option<Value>,
}

impl Collection {
    /// Shows changed details: what `Edit::changes` sends.
    fn apply(&mut self, changes: &Value) {
        if let Some(name) = changes["name"].as_str() {
            self.name = name.to_string();
            self.list.name = Some(self.name.clone());
        }
        if let Some(description) = changes["description"].as_str() {
            self.description = description.to_string();
        }
        self.public = changes["public"].as_bool().unwrap_or(self.public);
        self.collaborative = changes["collaborative"].as_bool().unwrap_or(self.collaborative);
    }

    /// What the header calls it, as Spotify does: a single of more than
    /// three songs is an EP.
    pub fn eyebrow(&self) -> &'static str {
        match (self.kind, self.album_type.as_str()) {
            (EntryKind::Album, "single") if self.all.len() > 3 => "EP",
            (EntryKind::Album, "single") => "SINGLE",
            (EntryKind::Album, "compilation") => "COMPILATION",
            (EntryKind::Album, _) => "ALBUM",
            _ if self.collaborative => "COLLABORATIVE PLAYLIST",
            _ if self.public => "PUBLIC PLAYLIST",
            _ => "PLAYLIST",
        }
    }

    fn new(kind: EntryKind, id: &str, height: f32) -> Self {
        Collection {
            kind,
            id: id.to_string(),
            uri: String::new(),
            name: String::new(),
            description: String::new(),
            owner: String::new(),
            owner_id: None,
            artists: Vec::new(),
            image: None,
            public: false,
            collaborative: false,
            snapshot: None,
            followers: 0,
            year: String::new(),
            album_type: String::new(),
            all: Vec::new(),
            added: Vec::new(),
            hidden: Vec::new(),
            list: TrackList { loading: true, height, ..TrackList::default() },
            filter: String::new(),
            sort: TrackSort::Custom,
            loading: true,
            error: None,
            saved: false,
            saved_known: false,
            finder: None,
            more: None,
            liked: false,
            edited: None,
        }
    }

    /// A row's place in the playlist as Spotify counts it.
    fn place(&self, row: usize) -> usize {
        self.hidden.iter().fold(row, |place, &hidden| if hidden <= place { place + 1 } else { place })
    }

    /// Takes songs off the page, and the dates they were added with them.
    pub fn take_out(&mut self, gone: impl Fn(&str) -> bool) {
        let keep: Vec<bool> = self.all.iter().map(|i| !gone(&i.uri)).collect();
        for row in (0..keep.len()).rev().filter(|&row| !keep[row]) {
            let place = self.place(row);
            self.hidden.iter_mut().filter(|h| **h > place).for_each(|h| *h -= 1);
        }
        let mut kept = keep.iter();
        self.all.retain(|_| *kept.next().unwrap_or(&true));
        let mut kept = keep.iter();
        self.added.retain(|_| *kept.next().unwrap_or(&true));
        self.rebuild();
    }

    /// The page's songs, from a playlist's entries as Spotify lists them.
    fn fill(&mut self, entries: &[Value]) {
        self.all.clear();
        self.added.clear();
        self.hidden.clear();
        for (place, e) in entries.iter().enumerate() {
            match to_item(web::entry_track(e), None) {
                Some(item) => {
                    self.all.push(item);
                    self.added.push(e["added_at"].as_str().unwrap_or_default().to_string());
                }
                None => self.hidden.push(place),
            }
        }
    }

    /// Puts songs in before row `at`, added just now. Their place in the
    /// playlist, as Spotify counts it.
    pub fn put(&mut self, at: usize, items: Vec<Item>) -> usize {
        let at = at.min(self.all.len());
        let place = self.place(at);
        self.hidden.iter_mut().filter(|h| **h >= place).for_each(|h| *h += items.len());
        let now = chrono::Utc::now().to_rfc3339();
        self.added.resize(self.all.len(), String::new());
        self.added.splice(at..at, vec![now; items.len()]);
        self.all.splice(at..at, items);
        self.rebuild();
        place
    }

    /// Moves row `from` into the gap before row `to`. The same move as Spotify
    /// counts it, or None when it would change nothing.
    pub fn shift(&mut self, from: usize, to: usize) -> Option<(usize, usize)> {
        if from >= self.all.len() || to > self.all.len() || from == to || from + 1 == to {
            return None;
        }
        let places = (self.place(from), self.place(to));
        self.added.resize(self.all.len(), String::new());
        let (item, added) = (self.all.remove(from), self.added.remove(from));
        self.hidden.iter_mut().filter(|h| **h > places.0).for_each(|h| *h -= 1);
        let row = if to > from { to - 1 } else { to };
        let place = self.place(row);
        self.hidden.iter_mut().filter(|h| **h >= place).for_each(|h| *h += 1);
        self.all.insert(row, item);
        self.added.insert(row, added);
        self.rebuild();
        self.list.selected = Some(row);
        Some(places)
    }

    /// Liked Songs, newest first.
    pub fn liked(height: f32) -> Self {
        let mut c = Collection::new(EntryKind::Playlist, "liked", height);
        c.liked = true;
        c.sort = TrackSort::Added;
        c
    }

    /// Owned by me, or collaborative: songs can be added and removed.
    pub fn editable(&self, me: Option<&str>) -> bool {
        self.liked || (self.kind == EntryKind::Playlist && (self.collaborative || (me.is_some() && self.owner_id.as_deref() == me)))
    }
    /// Only the owner may rename, change visibility or delete (Liked Songs can't be).
    pub fn owned(&self, me: Option<&str>) -> bool {
        !self.liked && self.kind == EntryKind::Playlist && me.is_some() && self.owner_id.as_deref() == me
    }
    /// Rows can be dragged to reorder only in custom order without a filter,
    /// so a shown index is a playlist index. Liked Songs keeps its own order.
    pub fn reorderable(&self, me: Option<&str>) -> bool {
        !self.liked && self.editable(me) && self.sort == TrackSort::Custom && self.filter.trim().is_empty()
    }
    pub fn duration_ms(&self) -> u64 {
        self.all.iter().map(|i| i.duration_ms as u64).sum()
    }

    pub(super) fn rebuild(&mut self) {
        let f = self.filter.trim().to_lowercase();
        let mut order: Vec<usize> = (0..self.all.len())
            .filter(|&i| {
                if f.is_empty() {
                    return true;
                }
                let t = &self.all[i];
                let artists = t.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(" ");
                let album = t.album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
                format!("{} {artists} {album}", t.name).to_lowercase().contains(&f)
            })
            .collect();
        let all = &self.all;
        let added = &self.added;
        match self.sort {
            TrackSort::Custom => {}
            TrackSort::Title => order.sort_by_key(|&i| all[i].name.to_lowercase()),
            TrackSort::Artist => order.sort_by_key(|&i| all[i].artists.first().map(|a| a.name.to_lowercase()).unwrap_or_default()),
            TrackSort::Album => order.sort_by_key(|&i| all[i].album.as_ref().map(|a| a.name.to_lowercase()).unwrap_or_default()),
            TrackSort::Added => order.sort_by(|&a, &b| added.get(b).cmp(&added.get(a))),
            TrackSort::Duration => order.sort_by_key(|&i| all[i].duration_ms),
        }
        self.list.items = order.into_iter().map(|i| self.all[i].clone()).collect();
        self.list.selected = None;
        self.list.hovered = None;
    }
}

// --- Editing a playlist ------------------------------------------------------

#[derive(Debug)]
pub struct Edit {
    pub page: Page,
    pub name: String,
    pub description: String,
    pub public: bool,
    pub collaborative: bool,
    /// The rest is the playlist's own by now. Until it has loaded, only what
    /// was typed is saved.
    pub known: bool,
    /// A new cover: a preview and the JPEG for Spotify, base64.
    pub cover: Option<(iced::widget::image::Handle, String)>,
    pub picking: bool,
    pub saving: bool,
}

impl Edit {
    fn new(page: Page) -> Self {
        Edit { page, name: String::new(), description: String::new(), public: false, collaborative: false, known: false, cover: None, picking: false, saving: false }
    }

    /// The playlist is here: it fills in what wasn't typed yet.
    fn fill(&mut self, c: &Collection) {
        if self.known {
            return;
        }
        for (field, own) in [(&mut self.name, &c.name), (&mut self.description, &c.description)] {
            if field.is_empty() {
                field.clone_from(own);
            }
        }
        (self.public, self.collaborative, self.known) = (c.public, c.collaborative, true);
    }

    /// What to tell Spotify. Its other two settings are only yours to change.
    fn changes(&self, owned: bool) -> Value {
        let mut changes = json!({ "name": self.name.trim() });
        if self.known || !self.description.trim().is_empty() {
            changes["description"] = json!(self.description.trim());
        }
        if self.known && owned {
            // Collaborative playlists can't be public.
            changes["public"] = json!(self.public && !self.collaborative);
            changes["collaborative"] = json!(self.collaborative);
        }
        changes
    }
}

// --- Drag and drop -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    /// Songs (or episodes), and the row they came from when it was a list row.
    Tracks { uris: Vec<String>, label: String, from: Option<(Page, usize)> },
    /// A whole playlist or album: its songs are added.
    Collection { kind: EntryKind, id: String, name: String },
    /// A row of the queue panel: moves within the queue, or adds the song elsewhere.
    Queue { list: List, index: usize, uri: String, label: String },
}

impl Payload {
    pub fn label(&self) -> String {
        match self {
            Payload::Tracks { uris, label, .. } if uris.len() == 1 => label.clone(),
            Payload::Tracks { uris, .. } => format!("{} songs", uris.len()),
            Payload::Collection { name, .. } | Payload::Queue { label: name, .. } => name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A playlist in the sidebar.
    Playlist(String),
    /// Liked Songs in the sidebar.
    Liked,
    /// Before this row of a playlist page.
    Row(Page, usize),
    /// Before this row of the queue ("Next in queue" or "Next from"); the
    /// list's length is its end.
    Queue(List, usize),
}

#[derive(Debug)]
pub struct Drag {
    pub payload: Payload,
    /// The pointer, in the window the drag started in.
    pub at: Point,
    /// Where a drop would go now.
    pub target: Option<Target>,
    /// The place under the pointer in the window the drag started in, as its
    /// rows report it.
    pub local: Option<Target>,
    /// The pointer is over the other window (the main window or the pop-out
    /// player): where, in that window's coordinates.
    pub across: Option<Point>,
    /// Where both windows are, once known: a drag can cross between them.
    pub cross: Option<Crossing>,
}

impl Drag {
    pub fn new(payload: Payload, at: Point) -> Self {
        Self { payload, at, target: None, local: None, across: None, cross: None }
    }
}

/// What a drag needs to reach the other window, asked for as it starts. The
/// other window gets no pointer events while the button is held (the window
/// the drag started in keeps them), so its rows are found by position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    /// Where the main window and the pop-out player are on the screen.
    pub main: Point,
    pub widget: Point,
    /// The playlists in the main window's sidebar, for a drag from the pop-out player.
    pub sidebar: Option<crate::ui::probe::Area>,
}

// --- Messages -------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Lib {
    Playlists(Result<Vec<Value>, String>),
    Saved(LibTab, Result<Vec<Value>, String>),
    Tab(LibTab),
    // How the library is shown: in the sidebar (true) or on its page.
    Sort(bool, LibSort),
    View(bool, LibView),
    Size(bool, f32),
    SizeDone,
    /// The sidebar's choices of that, shown or not.
    SideChoices,
    /// The folders the playlists are in, and one opened or closed.
    Folders(Result<Vec<Mark>, String>),
    Folder(String),
    Filter(String),
    Scrolled(iced::widget::scrollable::Viewport),
    SidebarScrolled(iced::widget::scrollable::Viewport),
    Open(Page),
    NewPlaylist,
    Created(Result<Value, String>),
    // Search
    Query(String),
    Fire(u64),
    Submit,
    Results(u64, SearchTab, Result<Value, String>),
    SearchTab(SearchTab),
    Recent(String),
    ForgetRecent(Option<String>),
    SearchScrolled(iced::widget::scrollable::Viewport),
    LinkTrack(Result<Value, String>),
    /// Plays a playlist or an album; true shuffles it.
    PlayCollection(EntryKind, String, bool),
    // Playlist and album pages
    Loaded(Page, Result<(Value, Vec<Value>), String>),
    CollFilter(Page, String),
    CollSort(Page, TrackSort),
    PlayAll(Page, bool),
    ToggleSave(Page),
    /// Whether an album is saved; None when Spotify didn't say.
    SavedState(Page, Option<bool>),
    /// Saving or removing a playlist or album failed: it was this before.
    SaveFailed(Page, bool, String),
    CopyLink(String),
    /// The tick on the button that copied this has been seen.
    Copied(String),
    FinderToggle(Page),
    FinderQuery(Page, String),
    FinderFire(Page, u64),
    FinderResults(Page, u64, Result<Vec<Item>, String>),
    FinderAdd(Page, usize),
    // Recommended songs
    Suggested(Page, Result<Vec<Item>, String>),
    /// Adds or plays the one with this uri.
    SuggestAdd(Page, String),
    SuggestPlay(Page, String),
    SuggestOthers(Page),
    Refresh(Page),
    // Editing
    Edit(Page),
    EditName(String),
    EditDescription(String),
    EditPublic(bool),
    EditCollaborative(bool),
    PickCover,
    CoverPicked(Result<Option<(Vec<u8>, String)>, String>),
    SaveEdit,
    EditSaved(Page, Result<(), String>),
    Delete,
    Deleted(Page, Result<(), String>),
    CancelEdit,
    // Drag and drop
    DragBegin(Payload, Point),
    /// Where the windows are, for a drag that may cross between them.
    Crossing(Option<Point>, Option<Point>, Option<crate::ui::probe::Area>),
    DragMove(Point),
    DragEnd,
    /// The system took the touch over: nothing is dropped.
    DragCancel,
    DropEnter(Target),
    DropLeave(Target),
    /// A drop or menu action finished: a toast on success, or the error.
    Applied(Option<Page>, Result<String, String>),
}

impl From<Lib> for Message {
    fn from(l: Lib) -> Self {
        Message::Lib(l)
    }
}

/// "1 h 23 min" or "42 min".
pub fn long_duration(ms: u64) -> String {
    let min = ms / 60_000;
    if min >= 60 {
        format!("{} h {} min", min / 60, min % 60)
    } else {
        format!("{min} min")
    }
}

/// Square-crops a picked image and encodes it as a JPEG under Spotify's
/// 256 KB limit (base64), trying smaller sizes and lower quality in turn.
pub fn encode_cover(bytes: &[u8]) -> Result<(Vec<u8>, String), String> {
    use base64::Engine as _;
    let img = ::image::load_from_memory(bytes).map_err(|e| format!("That picture couldn't be read: {e}"))?;
    let side = img.width().min(img.height());
    let square = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    for (size, quality) in [(640, 90), (640, 75), (480, 70), (300, 70)] {
        let rgb = square.resize_exact(size, size, ::image::imageops::FilterType::Lanczos3).into_rgb8();
        let mut out = Vec::new();
        let mut enc = ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        enc.encode_image(&rgb).map_err(err)?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&out);
        if b64.len() < 250_000 {
            return Ok((out, b64));
        }
    }
    Err("That picture is too large".into())
}

// --- Update ------------------------------------------------------------------

impl App {
    pub fn me(&self) -> Option<&str> {
        self.me_id.as_deref()
    }

    pub fn collection(&self, page: Page) -> Option<&Collection> {
        self.collections.get(&page)
    }

    /// Playlists songs can be added to.
    pub fn editable_playlists(&self) -> impl Iterator<Item = &Entry> {
        let me = self.me_id.clone();
        self.library.playlists().iter().filter(move |p| p.collaborative || (me.is_some() && p.owner_id == me))
    }

    /// Loads Your Library's playlists (the sidebar needs them on every page).
    pub(super) fn load_playlists(&mut self) -> Task<Message> {
        if self.demo || self.library.loaded[0] {
            return Task::none();
        }
        self.library.loaded[0] = true;
        let core = self.core.clone();
        let playlists = Task::perform(async move { core.web.playlists().await.map_err(err) }, |r| Message::Lib(Lib::Playlists(r)));
        // Liked Songs is listed with the playlists, with its song count.
        let core = self.core.clone();
        let liked = Task::perform(async move { core.web.liked_total().await.map_err(err) }, |r| Message::Save(super::saving::Save::LikedTotal(r)));
        let core = self.core.clone();
        let folders = Task::perform(async move { core.folders().await.map_err(err) }, |r| Message::Lib(Lib::Folders(r)));
        Task::batch([playlists, liked, folders])
    }

    fn load_tab(&mut self, tab: LibTab) -> Task<Message> {
        let i = tab.index();
        if self.demo || self.library.loaded[i] || tab == LibTab::Playlists {
            return self.load_playlists();
        }
        self.library.loaded[i] = true;
        self.library.loading = true;
        let core = self.core.clone();
        Task::perform(
            async move {
                match tab {
                    LibTab::Albums => core.web.saved_albums().await,
                    LibTab::Artists => core.web.followed_artists().await,
                    _ => core.web.saved_shows().await,
                }
                .map_err(err)
            },
            move |r| Message::Lib(Lib::Saved(tab, r)),
        )
    }

    /// Opens a playlist or album page, loading it the first time.
    pub(super) fn load_collection(&mut self, page: Page) -> Task<Message> {
        if page == Page::Liked {
            return self.load_liked();
        }
        let (kind, id) = match page {
            Page::Playlist(id) => (EntryKind::Playlist, id),
            Page::Album(id) => (EntryKind::Album, id),
            _ => return Task::none(),
        };
        self.forget_failed(page);
        if self.collections.contains_key(&page) {
            return Task::batch([self.visible_covers(page), self.header_cover(page), self.ask_saved(page)]);
        }
        let height = self.list_height;
        self.collections.insert(page, Collection::new(kind, id.as_str(), height));
        if self.demo {
            let (info, items) = crate::demo::collection(kind, id.as_str());
            return self.update(Message::Lib(Lib::Loaded(page, Ok((info, items)))));
        }
        let core = self.core.clone();
        let id = id.as_str().to_string();
        Task::perform(
            async move {
                match kind {
                    EntryKind::Playlist => {
                        core.playlist(&id).await.map_err(err)
                    }
                    _ => {
                        let mut info = core.web.album(&id).await.map_err(err)?;
                        let total = info["tracks"]["total"].as_u64().unwrap_or(0);
                        let first = info["tracks"]["items"].as_array().cloned().unwrap_or_default();
                        let items = if total as usize > first.len() { core.web.album_tracks(&id).await.map_err(err)? } else { first };
                        info["tracks"] = Value::Null;
                        Ok((info, items))
                    }
                }
            },
            move |r| Message::Lib(Lib::Loaded(page, r)),
        )
    }

    /// Where a whole list starts to play: at its first song or, shuffled, at
    /// any (a number to take modulo its length), with shuffle turned on.
    pub(super) fn first_song(&mut self, shuffle: bool) -> (usize, Task<Message>) {
        if !shuffle {
            return (0, Task::none());
        }
        let any = self.started.elapsed().as_nanos() as usize;
        let on = if self.player.shuffle { Task::none() } else { self.update(Message::Transport(spotidwid_core::Transport::Shuffle(true))) };
        (any, on)
    }

    /// A page that didn't load is loaded again the next time it's opened.
    pub(super) fn forget_failed(&mut self, page: Page) {
        if self.collections.get(&page).is_some_and(|c| !c.loading && c.error.is_some()) {
            self.collections.remove(&page);
        }
    }

    /// Asks whether an album is saved, until Spotify has said.
    fn ask_saved(&self, page: Page) -> Task<Message> {
        let Some(c) = self.collections.get(&page).filter(|c| c.kind == EntryKind::Album && !c.loading && c.error.is_none() && !c.saved_known) else { return Task::none() };
        if self.demo || !self.auth.web {
            return Task::none();
        }
        let (core, id) = (self.core.clone(), c.id.clone());
        Task::perform(async move { in_library(&core, Kind::Album, id).await }, move |saved| Message::Lib(Lib::SavedState(page, saved)))
    }

    /// Marks the playlist pages that are in Your Library, once both the list
    /// and the account are known.
    pub(super) fn mark_saved_playlists(&mut self) {
        let me = self.me_id.clone();
        for c in self.collections.values_mut().filter(|c| c.kind == EntryKind::Playlist && !c.liked) {
            c.saved = c.owned(me.as_deref()) || self.library.lists[0].iter().any(|p| p.id == c.id);
        }
    }

    /// Shows a playlist or album as in Your Library or not: on its page and in the lists.
    fn show_saved(&mut self, page: Page, saved: bool) {
        let Some(c) = self.collections.get_mut(&page) else { return };
        c.saved = saved;
        c.saved_known = true;
        if c.kind != EntryKind::Playlist {
            // The Albums tab reloads the next time it opens.
            self.library.loaded[1] = false;
            return;
        }
        let list = &mut self.library.lists[0];
        list.retain(|p| p.id != c.id);
        if saved {
            let info = json!({ "id": c.id, "uri": c.uri, "name": c.name, "owner": { "id": c.owner_id, "display_name": c.owner }, "images": c.image.as_ref().map(|u| json!([{ "url": u, "width": 300 }])).unwrap_or(json!([])) });
            if let Some(e) = Entry::from_playlist(&info) {
                list.insert(0, e);
            }
        }
        self.library.refresh();
    }

    /// Puts it on the clipboard, and a tick on its button for a moment.
    pub(super) fn copy(&mut self, what: String) -> Task<Message> {
        self.copied = Some(what.clone());
        let seen = what.clone();
        Task::batch([iced::clipboard::write(what), Task::perform(tokio::time::sleep(std::time::Duration::from_millis(1800)), move |()| Lib::Copied(seen.clone()).into())])
    }

    pub(super) fn header_cover(&mut self, page: Page) -> Task<Message> {
        match self.collections.get(&page).and_then(|c| c.image.clone()) {
            Some(url) => self.card_cover(&url),
            None => Task::none(),
        }
    }

    /// The sidebar is folded to icons and covers: by the setting, or because
    /// the window is narrow while a panel is open,
    /// unless it was opened by hand for now.
    pub fn sidebar_collapsed(&self) -> bool {
        sidebar_folds(&self.prefs, self.window_size.width, self.panel.full) && !self.sidebar_peek
    }

    pub(super) fn toggle_sidebar(&mut self) {
        let narrow_window = sidebar_crowded(&self.prefs, self.window_size.width, self.panel.full);
        if self.sidebar_collapsed() {
            self.prefs.sidebar_collapsed = false;
            self.sidebar_peek = narrow_window;
        } else if self.sidebar_peek {
            self.sidebar_peek = false;
        } else {
            self.prefs.sidebar_collapsed = true;
        }
        self.save_prefs();
    }

    /// Points the sidebar's spring where it should be; Some when the names
    /// and covers swapped at once (motion off).
    pub(super) fn sync_sidebar(&mut self) -> Option<Task<Message>> {
        if !sidebar_crowded(&self.prefs, self.window_size.width, self.panel.full) {
            // Wide again, or the panel closed: opening by hand is over.
            self.sidebar_peek = false;
        }
        let target = if self.sidebar_collapsed() { 1.0 } else { 0.0 };
        if self.motion.side.target == target {
            return None;
        }
        let was = self.sidebar_narrow();
        glide(self.motion_on(), &mut self.motion.side, target);
        (self.sidebar_narrow() != was).then(|| self.sidebar_relayout(was))
    }

    /// The sidebar shows icons and covers only: past the middle of its glide.
    pub fn sidebar_narrow(&self) -> bool {
        self.motion.side.value > 0.5
    }

    /// The measures of the sidebar's playlists.
    pub fn sidebar_cells(&self) -> Cells {
        self.sidebar_cells_if(self.sidebar_narrow())
    }

    fn sidebar_cells_if(&self, narrow: bool) -> Cells {
        if narrow { Cells::BARE } else { Cells::of(&self.library.side_look, self.sidebar_width() - crate::ui::theme::S2 * 2.0, false) }
    }

    /// About how wide the page is.
    fn page_width(&self) -> f32 {
        let side = if self.sidebar_collapsed() { super::panel::SIDEBAR_NARROW } else { self.sidebar_width() };
        let panel = if self.prefs.panel.is_some() { self.panel_width() } else { 0.0 };
        (self.window_size.width - side - panel - 40.0).max(200.0)
    }

    /// The sidebar swapped names for covers or back: keep the same playlist
    /// at the top and load covers for the rows now on screen.
    pub(super) fn sidebar_relayout(&mut self, was_narrow: bool) -> Task<Message> {
        let (old, new) = (self.sidebar_cells_if(was_narrow), self.sidebar_cells());
        let y = self.library.sidebar.offset / old.row * old.across as f32 / new.across as f32 * new.row;
        self.library.sidebar.offset = y;
        Task::batch([op::scroll_to(super::panel::sidebar_id(), AbsoluteOffset { x: 0.0, y }), self.entry_covers()])
    }

    /// Covers for the entry rows on screen in Library, the sidebar and search.
    pub(super) fn entry_covers(&mut self) -> Task<Message> {
        let mut urls: Vec<String> = Vec::new();
        // Those on cards.
        let mut cards: Vec<String> = Vec::new();
        let mut listed = |cells: Cells, rows: &Rows, lines: &[Line], list: &[Entry], spare: usize| {
            let w = cells.window(rows, lines.len());
            for line in &lines[w.start.saturating_sub(spare)..(w.end + spare).min(lines.len())] {
                let Line::Entry { at, .. } = line else { continue };
                match cells.cover {
                    0.0 => {}
                    ..=48.0 => urls.extend(list[*at].thumb()),
                    _ => cards.extend(list[*at].image.clone()),
                }
            }
        };
        let library = &self.library;
        listed(self.sidebar_cells(), &library.sidebar, &library.side, library.playlists(), 0);
        match self.page {
            Page::Library => {
                let cells = Cells::of(&library.look, self.page_width(), true);
                // The page knows its width better: a few more, to be sure.
                listed(cells, &library.rows, &library.shown, library.current(), cells.across * 2);
            }
            Page::Search => {
                let s = &self.search;
                if s.tab == SearchTab::All {
                    for e in s.artists.iter().chain(&s.albums).chain(&s.playlists).chain(&s.shows).take(40) {
                        cards.extend(e.image.clone());
                    }
                    // The top result can be a song.
                    cards.extend(s.songs.items.first().and_then(|t| t.image.clone()));
                } else {
                    let list = s.entries(s.tab);
                    urls.extend(list[s.rows.window(list.len(), ENTRY_HEIGHT)].iter().filter_map(Entry::thumb));
                }
                if self.query_is_empty() {
                    cards.extend(self.library.playlists().iter().take(12).filter_map(|e| e.image.clone()));
                }
            }
            _ => {}
        }
        let mut tasks: Vec<_> = urls.iter().map(|u| self.cover(u, crate::covers::THUMB_PX)).collect();
        tasks.extend(cards.iter().map(|u| self.card_cover(u)));
        Task::batch(tasks)
    }

    pub fn query_is_empty(&self) -> bool {
        self.search.query.trim().is_empty()
    }

    fn remember_search(&mut self, q: &str) {
        let q = q.trim().to_string();
        if q.is_empty() || web::parse_spotify_link(&q).is_some() {
            return;
        }
        self.prefs.recent_searches.retain(|r| !r.eq_ignore_ascii_case(&q));
        self.prefs.recent_searches.insert(0, q);
        self.prefs.recent_searches.truncate(12);
        self.save_prefs();
    }

    fn run_search(&mut self) -> Task<Message> {
        let q = self.search.query.trim().to_string();
        if q.is_empty() {
            self.search.loading = false;
            return Task::none();
        }
        if let Some((kind, id)) = web::parse_spotify_link(&q) {
            return self.open_link(kind, id);
        }
        self.search.loading = true;
        self.search.error = None;
        let seq = self.search.seq;
        let tab = self.search.tab;
        if self.demo {
            return Task::done(Message::Lib(Lib::Results(seq, tab, Ok(crate::demo::search(&q)))));
        }
        let core = self.core.clone();
        let limit = if tab == SearchTab::All { 10 } else { 50 };
        Task::perform(async move { core.web.search(&q, tab.types(), limit, 0).await.map_err(err) }, move |r| Message::Lib(Lib::Results(seq, tab, r)))
    }

    fn open_link(&mut self, kind: Kind, id: String) -> Task<Message> {
        self.search.query.clear();
        let Some(sid) = Sid::new(&id) else { return Task::none() };
        match kind {
            Kind::Playlist => self.go(Page::Playlist(sid), true),
            Kind::Album => self.go(Page::Album(sid), true),
            Kind::Track => {
                let core = self.core.clone();
                Task::perform(async move { core.web.track(&id).await.map_err(err) }, |r| Message::Lib(Lib::LinkTrack(r)))
            }
            Kind::Artist => self.go(Page::Artist(sid), true),
            Kind::Show => self.go(Page::Show(sid), true),
            Kind::Episode => self.open_episode_link(id),
        }
    }

    pub(super) fn play_items(&self, items: Vec<Item>, index: usize, name: Option<String>, uri: Option<String>) -> Task<Message> {
        if self.demo || items.is_empty() {
            return Task::none();
        }
        self.play_from(items, index, name, uri, 0)
    }

    /// Songs of a playlist or album, for dropping or playing it whole.
    pub(super) async fn collection_uris(core: &spotidwid_core::Core, kind: EntryKind, id: &str) -> Result<Vec<Item>, String> {
        Ok(match kind {
            EntryKind::Playlist => core.playlist(id).await.map_err(err)?.1.iter().filter_map(|e| to_item(web::entry_track(e), None)).collect(),
            _ => {
                let album = core.web.album(id).await.map_err(err)?;
                core.web.album_tracks(id).await.map_err(err)?.iter().filter_map(|t| to_item(t, Some(&album))).collect()
            }
        })
    }

    /// Changes how the sidebar or the page shows the library.
    fn library_look(&mut self, side: bool, change: impl FnOnce(&mut LibLook)) -> Task<Message> {
        let look = if side { &mut self.library.side_look } else { &mut self.library.look };
        let was = *look;
        change(look);
        let new = *look;
        (self.prefs.sidebar_look, self.prefs.library_look) = (self.library.side_look, self.library.look);
        self.library.refresh();
        // While a size is being dragged, it's saved once it's let go.
        if (was.view, was.sort) != (new.view, new.sort) {
            self.save_prefs();
            // Another order or shape: from the top.
            let (id, rows) = if side { (super::panel::sidebar_id(), &mut self.library.sidebar) } else { (Page::Library.scroll_id(), &mut self.library.rows) };
            rows.offset = 0.0;
            return Task::batch([op::scroll_to(id, AbsoluteOffset { x: 0.0, y: 0.0 }), self.entry_covers()]);
        }
        self.entry_covers()
    }

    /// Pins a playlist to the top, or lets it go.
    pub(super) fn pin(&mut self, id: String, on: bool) -> Task<Message> {
        self.library.pins.retain(|p| *p != id);
        if on {
            self.library.pins.push(id);
        }
        self.prefs.pins = self.library.pins.clone();
        self.library.refresh();
        self.save_prefs();
        self.entry_covers()
    }

    pub(super) fn library_update(&mut self, msg: Lib) -> Task<Message> {
        match msg {
            Lib::Playlists(r) => match r {
                Ok(list) => {
                    self.library.lists[0] = list.iter().filter_map(Entry::from_playlist).collect();
                    self.library.refresh();
                    self.mark_saved_playlists();
                    return self.entry_covers();
                }
                Err(e) => {
                    self.library.loaded[0] = false;
                    self.toast(format!("Your playlists didn't load: {e}"));
                }
            },
            Lib::Saved(tab, r) => {
                self.library.loading = false;
                match r {
                    Ok(list) => {
                        self.library.lists[tab.index()] = list
                            .iter()
                            .filter_map(|v| {
                                match tab {
                                    LibTab::Albums => Entry::from_album(if v["album"].is_null() { &v["item"] } else { &v["album"] }),
                                    LibTab::Artists => Entry::from_artist(v),
                                    _ => Entry::from_show(if v["show"].is_null() { &v["item"] } else { &v["show"] }),
                                }
                            })
                            .collect();
                        self.library.refresh();
                        return self.entry_covers();
                    }
                    Err(e) => {
                        self.library.loaded[tab.index()] = false;
                        self.toast(e);
                    }
                }
            }
            Lib::Tab(tab) => {
                self.library.tab = tab;
                self.library.rows = Rows { height: self.library.rows.height, offset: 0.0 };
                self.library.refresh();
                let scroll = op::scroll_to(Page::Library.scroll_id(), AbsoluteOffset { x: 0.0, y: 0.0 });
                return Task::batch([self.load_tab(tab), self.entry_covers(), scroll]);
            }
            Lib::Sort(side, sort) => return self.library_look(side, |look| look.sort = sort),
            Lib::View(side, view) => return self.library_look(side, |look| look.view = view),
            Lib::Size(side, size) => return self.library_look(side, |look| look.set_size(size)),
            Lib::SizeDone => self.save_prefs(),
            Lib::SideChoices => self.library.side_choices ^= true,
            Lib::Folders(found) => match found {
                Ok(marks) => {
                    if marks != self.library.marks {
                        self.prefs.folders = marks.clone();
                        self.library.marks = marks;
                        self.library.refresh();
                        self.save_prefs();
                    }
                    return self.entry_covers();
                }
                // The ones from last time stay.
                Err(e) => log::warn!("the playlists' folders: {e}"),
            },
            Lib::Folder(id) => {
                if !self.library.open.remove(&id) {
                    self.library.open.insert(id);
                }
                self.prefs.folders_open = self.library.open.iter().cloned().collect();
                self.prefs.folders_open.sort();
                self.library.refresh();
                self.save_prefs();
                return self.entry_covers();
            }
            Lib::Filter(f) => {
                self.library.filter = f;
                self.library.refresh();
                return self.entry_covers();
            }
            Lib::Scrolled(v) => {
                self.library.rows = Rows { offset: v.absolute_offset().y, height: v.bounds().height };
                self.prefs.scroll.insert(Page::Library.key(), self.library.rows.offset);
                return self.entry_covers();
            }
            Lib::SidebarScrolled(v) => {
                self.library.sidebar = Rows { offset: v.absolute_offset().y, height: v.bounds().height };
                return self.entry_covers();
            }
            Lib::Open(page) => return self.go(page, true),
            Lib::NewPlaylist => {
                let n = self.editable_playlists().count() + 1;
                let name = format!("My Playlist #{n}");
                if self.demo {
                    let v = demo_playlist(format!("demonew{n:015}"), &name);
                    return self.update(Message::Lib(Lib::Created(Ok(v))));
                }
                let Some(me) = self.known_me() else { return Task::none() };
                let core = self.core.clone();
                return Task::perform(async move { core.web.create_playlist(&me, &name, "", false).await.map_err(err) }, |r| Message::Lib(Lib::Created(r)));
            }
            Lib::Created(r) => match r {
                Ok(v) => {
                    if let Some(entry) = Entry::from_playlist(&v) {
                        let page = entry.page();
                        self.library.lists[0].insert(0, entry);
                        self.library.refresh();
                        if let Some(page) = page {
                            let open = self.go(page, true);
                            let edit = self.update(Message::Lib(Lib::Edit(page)));
                            return Task::batch([open, edit]);
                        }
                    }
                }
                Err(e) => self.toast(format!("Couldn't create the playlist: {e}")),
            },

            // --- Search ---------------------------------------------------------
            Lib::Query(q) => {
                if self.jam_from_search(&q) {
                    return Task::none();
                }
                self.search.query = q;
                self.search.seq += 1;
                let seq = self.search.seq;
                let go = if self.page != Page::Search && !self.query_is_empty() { self.go(Page::Search, true) } else { Task::none() };
                if self.query_is_empty() {
                    self.search.loading = false;
                    return Task::batch([go, self.entry_covers()]);
                }
                // Search once typing pauses; pasted links open at once.
                let wait = if web::parse_spotify_link(self.search.query.trim()).is_some() { 0 } else { 280 };
                return Task::batch([go, Task::perform(tokio::time::sleep(Duration::from_millis(wait)), move |_| Message::Lib(Lib::Fire(seq)))]);
            }
            Lib::Fire(seq) if seq == self.search.seq => return self.run_search(),
            Lib::Fire(_) => {}
            Lib::Submit => {
                let q = self.search.query.clone();
                self.remember_search(&q);
                self.search.seq += 1;
                return self.run_search();
            }
            Lib::Results(seq, tab, r) => {
                if seq != self.search.seq || tab != self.search.tab {
                    return Task::none();
                }
                self.search.loading = false;
                match r {
                    Ok(v) => {
                        self.search.shown_query = self.search.query.trim().to_string();
                        self.search.songs.items = v["tracks"]["items"].as_array().map(|a| a.iter().filter_map(|t| to_item(t, None)).collect()).unwrap_or_default();
                        self.search.songs.selected = None;
                        self.search.songs.name = Some(format!("Search: {}", self.search.shown_query));
                        self.search.songs.uri = None;
                        let list = |key: &str, f: fn(&Value) -> Option<Entry>| -> Vec<Entry> {
                            v[key]["items"].as_array().map(|a| a.iter().filter(|x| !x.is_null()).filter_map(f).collect()).unwrap_or_default()
                        };
                        self.search.artists = list("artists", Entry::from_artist);
                        self.search.albums = list("albums", Entry::from_album);
                        self.search.playlists = list("playlists", Entry::from_playlist);
                        self.search.shows = list("shows", Entry::from_show);
                        self.search.rows.offset = 0.0;
                        return Task::batch([self.visible_covers(Page::Search), self.entry_covers()]);
                    }
                    Err(e) => self.search.error = Some(e),
                }
            }
            Lib::SearchTab(tab) => {
                self.search.tab = tab;
                self.search.seq += 1;
                return self.run_search();
            }
            Lib::Recent(q) => {
                self.search.query = q.clone();
                self.remember_search(&q);
                self.search.seq += 1;
                return Task::batch([self.run_search(), self.open_search()]);
            }
            Lib::ForgetRecent(q) => {
                match q {
                    Some(q) => self.prefs.recent_searches.retain(|r| *r != q),
                    None => self.prefs.recent_searches.clear(),
                }
                self.save_prefs();
            }
            Lib::SearchScrolled(v) => {
                self.search.rows = Rows { offset: v.absolute_offset().y, height: v.bounds().height };
                return self.entry_covers();
            }
            Lib::LinkTrack(r) => match r {
                Ok(t) => {
                    let album = t["album"]["id"].as_str().and_then(Sid::new);
                    let item = to_item(&t, None);
                    let name = t["name"].as_str().map(str::to_string);
                    let mut tasks = vec![];
                    if let Some(a) = album {
                        tasks.push(self.go(Page::Album(a), true));
                    }
                    if let Some(item) = item {
                        tasks.push(self.play_items(vec![item], 0, name, None));
                    }
                    return Task::batch(tasks);
                }
                Err(e) => self.toast(e),
            },
            Lib::PlayCollection(kind, id, shuffle) => {
                if self.demo {
                    return Task::none();
                }
                let context = format!("spotify:{}:{id}", kind.api().as_str());
                let (first, shuffled) = self.first_song(shuffle);
                if let Some(task) = self.remote_play(Vec::new(), 0, Some(context.clone()), 0) {
                    return Task::batch([shuffled, task]);
                }
                let core = self.core.clone();
                let play = Task::perform(
                    async move {
                        let items = App::collection_uris(&core, kind, &id).await?;
                        let first = first % items.len().max(1);
                        core.play_context(items, first, None, Some(context), 0).await.map_err(err)
                    },
                    Message::Done,
                );
                return Task::batch([shuffled, play]);
            }

            // --- Playlist and album pages --------------------------------------
            Lib::Loaded(page, r) => {
                {
                    let Some(c) = self.collections.get_mut(&page) else { return Task::none() };
                    c.loading = false;
                    c.list.loading = false;
                    match r {
                        Ok((info, items)) => {
                            c.uri = info["uri"].as_str().unwrap_or_default().to_string();
                            c.name = info["name"].as_str().unwrap_or_default().to_string();
                            c.description = strip_html(info["description"].as_str().unwrap_or_default());
                            c.image = img(&info["images"], 300);
                            c.snapshot = info["snapshot_id"].as_str().map(str::to_string);
                            c.followers = info["followers"]["total"].as_u64().unwrap_or(0);
                            c.public = info["public"].as_bool().unwrap_or(false);
                            c.collaborative = info["collaborative"].as_bool().unwrap_or(false);
                            if c.kind == EntryKind::Album {
                                c.owner = names(&info["artists"]);
                                c.artists = info["artists"].as_array().into_iter().flatten().filter_map(|a| Some(spotidwid_core::queue::Named { id: a["id"].as_str().unwrap_or_default().into(), name: a["name"].as_str()?.into() })).collect();
                                c.year = info["release_date"].as_str().unwrap_or_default().chars().take(4).collect();
                                c.album_type = info["album_type"].as_str().unwrap_or_default().to_string();
                                c.all = items.iter().filter_map(|t| to_item(t, Some(&info))).collect();
                                c.added = vec![String::new(); c.all.len()];
                            } else {
                                c.owner = info["owner"]["display_name"].as_str().or(info["owner"]["id"].as_str()).unwrap_or_default().to_string();
                                c.owner_id = info["owner"]["id"].as_str().map(str::to_string);
                                c.fill(&items);
                                if let Some(changes) = c.edited.take() {
                                    c.apply(&changes);
                                }
                                // Its editor may have opened before it was here.
                                if let Some(e) = self.edit.as_mut().filter(|e| e.page == page) {
                                    e.fill(c);
                                }
                            }
                            c.list.name = Some(c.name.clone());
                            c.list.uri = Some(c.uri.clone()).filter(|u| !u.is_empty());
                            c.rebuild();
                        }
                        Err(e) => {
                            c.error = Some(e.clone());
                            c.list.error = Some(e);
                        }
                    }
                }
                if page == Page::Liked {
                    return self.liked_loaded();
                }
                self.mark_saved_playlists();
                let more = self.near_the_end(page);
                return Task::batch([more, self.visible_covers(page), self.header_cover(page), self.ask_saved(page)]);
            }
            Lib::CollFilter(page, f) => {
                if let Some(c) = self.collections.get_mut(&page) {
                    c.filter = f;
                    c.rebuild();
                }
                return self.visible_covers(page);
            }
            Lib::CollSort(page, sort) => {
                if let Some(c) = self.collections.get_mut(&page) {
                    c.sort = sort;
                    c.rebuild();
                }
                return self.visible_covers(page);
            }
            Lib::PlayAll(page, shuffle) => {
                let Some(c) = self.collections.get(&page) else { return Task::none() };
                if c.all.is_empty() {
                    return Task::none();
                }
                // Playing what is playing pauses it.
                let this = self.queue.context_uri.as_deref() == Some(c.uri.as_str()) && !c.uri.is_empty();
                if this && !shuffle {
                    return self.update(Message::Transport(spotidwid_core::Transport::Toggle));
                }
                let (items, name, uri) = (c.all.clone(), c.name.clone(), Some(c.uri.clone()).filter(|u| !u.is_empty()));
                let (first, shuffled) = self.first_song(shuffle);
                let first = first % items.len();
                return Task::batch([shuffled, self.play_items(items, first, Some(name), uri)]);
            }
            Lib::ToggleSave(page) => {
                let Some(c) = self.collections.get(&page) else { return Task::none() };
                let (save, kind, id) = (!c.saved, c.kind.api(), c.id.clone());
                self.show_saved(page, save);
                if self.demo {
                    return Task::none();
                }
                let core = self.core.clone();
                let what = if save { "Saved to Your Library" } else { "Removed from Your Library" };
                return Task::perform(async move { core.web.library_set(kind, &[id], save).await.map_err(err) }, move |r| {
                    Message::Lib(match r {
                        Ok(()) => Lib::Applied(None, Ok(what.to_string())),
                        Err(e) => Lib::SaveFailed(page, !save, e),
                    })
                });
            }
            Lib::SaveFailed(page, was, e) => {
                self.show_saved(page, was);
                self.toast(e);
            }
            Lib::SavedState(page, saved) => {
                // What you clicked meanwhile counts for more than the answer.
                if let (Some(c), Some(saved)) = (self.collections.get_mut(&page).filter(|c| !c.saved_known), saved) {
                    c.saved = saved;
                    c.saved_known = true;
                }
            }
            Lib::CopyLink(url) => {
                self.toast("Link copied");
                return self.copy(url);
            }
            Lib::Copied(what) => {
                if self.copied.as_ref() == Some(&what) {
                    self.copied = None;
                }
            }
            Lib::FinderToggle(page) => {
                if let Some(c) = self.collections.get_mut(&page) {
                    c.finder = if c.finder.is_some() { None } else { Some(Finder::default()) };
                }
                return op::focus(iced::widget::Id::new("finder-input"));
            }
            Lib::FinderQuery(page, q) => {
                let Some(f) = self.collections.get_mut(&page).and_then(|c| c.finder.as_mut()) else { return Task::none() };
                f.query = q;
                f.seq += 1;
                let seq = f.seq;
                if f.query.trim().is_empty() {
                    f.results.clear();
                    return Task::none();
                }
                return Task::perform(tokio::time::sleep(Duration::from_millis(300)), move |_| Message::Lib(Lib::FinderFire(page, seq)));
            }
            Lib::FinderFire(page, seq) => {
                let Some(f) = self.collections.get(&page).and_then(|c| c.finder.as_ref()) else { return Task::none() };
                if f.seq != seq {
                    return Task::none();
                }
                let q = f.query.trim().to_string();
                if self.demo {
                    let items = crate::demo::search(&q)["tracks"]["items"].as_array().map(|a| a.iter().filter_map(|t| to_item(t, None)).take(8).collect()).unwrap_or_default();
                    return Task::done(Message::Lib(Lib::FinderResults(page, seq, Ok(items))));
                }
                let core = self.core.clone();
                return Task::perform(
                    async move {
                        let r = core.web.search(&q, "track", 8, 0).await.map_err(err)?;
                        Ok(r["tracks"]["items"].as_array().map(|a| a.iter().filter_map(|t| to_item(t, None)).collect()).unwrap_or_default())
                    },
                    move |r| Message::Lib(Lib::FinderResults(page, seq, r)),
                );
            }
            Lib::FinderResults(page, seq, r) => {
                let Some(f) = self.collections.get_mut(&page).and_then(|c| c.finder.as_mut()) else { return Task::none() };
                if f.seq == seq {
                    match r {
                        Ok(items) => f.results = items,
                        Err(e) => {
                            f.results.clear();
                            self.toast(e);
                        }
                    }
                }
                let urls: Vec<String> = self.collections[&page].finder.iter().flat_map(|f| f.results.iter().filter_map(|i| i.image.as_deref().map(crate::covers::thumb_url))).collect();
                return Task::batch(urls.iter().map(|u| self.cover(u, crate::covers::THUMB_PX)).collect::<Vec<_>>());
            }
            Lib::FinderAdd(page, index) => {
                let Some(item) = self.collections.get(&page).and_then(|c| c.finder.as_ref()).and_then(|f| f.results.get(index)).cloned() else { return Task::none() };
                return self.add_items(page, vec![item], None);
            }
            Lib::Suggested(page, found) => return self.suggested(page, found),
            Lib::SuggestAdd(page, uri) => return self.add_suggested(page, &uri),
            Lib::SuggestPlay(page, uri) => return self.play_suggested(page, &uri),
            Lib::SuggestOthers(page) => return self.other_suggestions(page),
            Lib::Refresh(page) => {
                self.collections.remove(&page);
                if self.page == page {
                    return self.load_collection(page);
                }
            }

            // --- Editing ----------------------------------------------------------
            Lib::Edit(page) => {
                let mut edit = Edit::new(page);
                match self.collections.get(&page).filter(|c| !c.loading && c.error.is_none()) {
                    Some(c) => edit.fill(c),
                    // Not here yet (a brand-new one, or picked in a menu): its name for now.
                    None => edit.name = self.library.playlists().iter().find(|p| p.page() == Some(page)).map(|p| p.name.clone()).unwrap_or_default(),
                }
                self.edit = Some(edit);
                return op::focus(iced::widget::Id::new("edit-name"));
            }
            Lib::EditName(s) => {
                if let Some(e) = &mut self.edit {
                    e.name = s.chars().take(100).collect();
                }
            }
            Lib::EditDescription(s) => {
                if let Some(e) = &mut self.edit {
                    e.description = s.chars().take(300).collect();
                }
            }
            Lib::EditPublic(on) => {
                if let Some(e) = &mut self.edit {
                    e.public = on;
                    if on {
                        e.collaborative = false;
                    }
                }
            }
            Lib::EditCollaborative(on) => {
                if let Some(e) = &mut self.edit {
                    // Collaborative playlists can't be public.
                    e.collaborative = on;
                    if on {
                        e.public = false;
                    }
                }
            }
            Lib::PickCover => {
                if let Some(e) = &mut self.edit {
                    e.picking = true;
                }
                return Task::perform(
                    async {
                        let Some(file) = rfd::AsyncFileDialog::new().set_title("Choose a playlist cover").add_filter("Pictures", &["jpg", "jpeg", "png", "webp"]).pick_file().await else {
                            return Ok(None);
                        };
                        let bytes = file.read().await;
                        tokio::task::spawn_blocking(move || encode_cover(&bytes)).await.map_err(err)?.map(Some)
                    },
                    |r| Message::Lib(Lib::CoverPicked(r)),
                );
            }
            Lib::CoverPicked(r) => {
                if let Some(e) = &mut self.edit {
                    e.picking = false;
                    match r {
                        Ok(Some((jpeg, b64))) => e.cover = Some((iced::widget::image::Handle::from_bytes(jpeg), b64)),
                        Ok(None) => {}
                        Err(msg) => self.toast(msg),
                    }
                }
            }
            Lib::SaveEdit => {
                let me = self.me_id.clone();
                let Some(e) = &mut self.edit else { return Task::none() };
                if e.name.trim().is_empty() {
                    self.toast("A playlist needs a name.");
                    return Task::none();
                }
                e.saving = true;
                let page = e.page;
                let owned = self.collections.get(&page).is_some_and(|c| c.owned(me.as_deref()));
                let body = e.changes(owned);
                let cover = e.cover.as_ref().map(|c| c.1.clone());
                // Show the change at once; a failure reloads.
                let name = e.name.trim().to_string();
                let cover_handle = e.cover.as_ref().map(|c| c.0.clone());
                if let Some(c) = self.collections.get_mut(&page) {
                    c.apply(&body);
                    c.edited = c.loading.then(|| body.clone());
                    if let (Some(h), Some(_)) = (cover_handle, &cover) {
                        let key = format!("local://cover/{}", c.id);
                        self.covers.put_handle(key.clone(), h);
                        c.image = Some(key.clone());
                        if let Some(p) = self.library.lists[0].iter_mut().find(|p| p.id == c.id) {
                            p.image = Some(key);
                        }
                    }
                }
                let id = match page {
                    Page::Playlist(id) => id.as_str().to_string(),
                    _ => return Task::none(),
                };
                if let Some(p) = self.library.lists[0].iter_mut().find(|p| p.id == id) {
                    p.name = name;
                }
                self.library.refresh();
                if self.demo {
                    return Task::done(Message::Lib(Lib::EditSaved(page, Ok(()))));
                }
                let core = self.core.clone();
                return Task::perform(
                    async move {
                        core.web.update_playlist(&id, body).await.map_err(err)?;
                        if let Some(b64) = cover {
                            core.web.upload_playlist_cover(&id, b64).await.map_err(err)?;
                        }
                        Ok(())
                    },
                    move |r| Message::Lib(Lib::EditSaved(page, r)),
                );
            }
            Lib::EditSaved(page, r) => match r {
                Ok(()) => {
                    self.edit = None;
                    self.toast("Saved");
                }
                Err(e) => {
                    if let Some(ed) = &mut self.edit {
                        ed.saving = false;
                    }
                    self.toast(format!("Couldn't save: {e}"));
                    return self.update(Message::Lib(Lib::Refresh(page)));
                }
            },
            // Sent by a hold-to-confirm button: the hold was the confirmation.
            Lib::Delete => {
                let Some(e) = &self.edit else { return Task::none() };
                let page = e.page;
                let Page::Playlist(id) = page else { return Task::none() };
                let id = id.as_str().to_string();
                if self.demo {
                    return Task::done(Message::Lib(Lib::Deleted(page, Ok(()))));
                }
                let core = self.core.clone();
                return Task::perform(async move { core.web.library_set(Kind::Playlist, &[id], false).await.map_err(err) }, move |r| Message::Lib(Lib::Deleted(page, r)));
            }
            Lib::Deleted(page, r) => match r {
                Ok(()) => {
                    self.edit = None;
                    if let Page::Playlist(id) = page {
                        self.library.lists[0].retain(|p| p.id != id.as_str());
                        self.library.refresh();
                    }
                    self.collections.remove(&page);
                    self.back.retain(|p| *p != page);
                    self.toast("Removed from Your Library");
                    if self.page == page {
                        return self.go(Page::Library, false);
                    }
                }
                Err(e) => self.toast(format!("Couldn't delete: {e}")),
            },
            Lib::CancelEdit => self.edit = None,

            // --- Drag and drop -------------------------------------------------
            Lib::DragBegin(payload, at) => {
                self.menu = None;
                self.drag = Some(Drag::new(payload, at));
                return self.ask_crossing();
            }
            Lib::Crossing(main, widget, sidebar) => {
                if let (Some(d), Some(main), Some(widget)) = (&mut self.drag, main, widget) {
                    d.cross = Some(Crossing { main, widget, sidebar });
                }
            }
            Lib::DragMove(at) => {
                if let Some(d) = &mut self.drag {
                    d.at = at;
                }
                self.drag_across();
            }
            Lib::DropEnter(target) => {
                if self.drag.is_none() {
                    return Task::none();
                }
                let me = self.me_id.clone();
                // A sorted or filtered list has no "before this row": songs from
                // elsewhere go to the playlist, its own have nowhere to go.
                let (target, ok) = match target {
                    Target::Row(page, row) => match self.collections.get(&page).filter(|c| c.editable(me.as_deref())) {
                        Some(c) if c.reorderable(me.as_deref()) => (Target::Row(page, row), true),
                        Some(c) => {
                            let own = matches!(&self.drag, Some(Drag { payload: Payload::Tracks { from: Some((p, _)), .. }, .. }) if *p == page);
                            (if c.liked { Target::Liked } else { Target::Playlist(c.id.clone()) }, !own)
                        }
                        None => (Target::Row(page, row), false),
                    },
                    target => (target, true),
                };
                let ok = ok && match &target {
                    Target::Row(..) => true,
                    Target::Playlist(id) => self.editable_playlists().any(|p| p.id == *id),
                    Target::Liked => true,
                    Target::Queue(..) => self.queue_editable(),
                };
                if let (Some(d), true) = (&mut self.drag, ok) {
                    d.local = Some(target);
                    if d.across.is_none() {
                        d.target = d.local.clone();
                    }
                }
            }
            Lib::DropLeave(target) => {
                if let Some(d) = &mut self.drag {
                    if d.local.as_ref() == Some(&target) {
                        d.local = None;
                        if d.across.is_none() {
                            d.target = None;
                        }
                    }
                }
            }
            Lib::DragCancel => self.drag = None,
            Lib::DragEnd => {
                let Some(drag) = self.drag.take() else { return Task::none() };
                let Some(target) = drag.target else { return Task::none() };
                return self.drop_on(drag.payload, target);
            }
            Lib::Applied(page, r) => {
                match r {
                    Ok(msg) if !msg.is_empty() => self.toast(msg),
                    Ok(_) => {}
                    Err(e) => self.toast(e),
                }
                if let Some(page) = page {
                    return self.update(Message::Lib(Lib::Refresh(page)));
                }
            }
        }
        Task::none()
    }

    /// The pointer left a playlist's rows while dragging: its drop place goes.
    pub(super) fn row_drop_leave(&mut self, page: Page) -> Task<Message> {
        let Some(target) = self.drag.as_ref().and_then(|d| d.local.clone()) else { return Task::none() };
        let here = match &target {
            Target::Row(p, _) => *p == page,
            // Its rows stood for the whole playlist (see `DropEnter`).
            Target::Playlist(id) => Sid::new(id).is_some_and(|id| page == Page::Playlist(id)),
            Target::Liked => page == Page::Liked,
            Target::Queue(..) => false,
        };
        if here { self.update(Message::Lib(Lib::DropLeave(target))) } else { Task::none() }
    }

    /// Adds songs to a playlist (at `position`, or the end), updating the page
    /// when it is open.
    pub(super) fn add_items(&mut self, page: Page, items: Vec<Item>, position: Option<usize>) -> Task<Message> {
        if page == Page::Liked {
            return self.set_liked(items, true, true);
        }
        self.add_to_playlist(page, items, position, true)
    }

    /// Adds songs to a playlist, with a toast saying so when `toast` is set.
    pub(super) fn add_to_playlist(&mut self, page: Page, items: Vec<Item>, position: Option<usize>, toast: bool) -> Task<Message> {
        let Page::Playlist(id) = page else { return Task::none() };
        let name = self.collections.get(&page).map(|c| c.name.clone()).or_else(|| self.library.playlists().iter().find(|p| p.id == id.as_str()).map(|p| p.name.clone())).unwrap_or_default();
        let uris: Vec<String> = items.iter().map(|i| i.uri.clone()).collect();
        // The row says where only while rows are in the playlist's own order.
        let mut position = position;
        if let Some(c) = self.collections.get_mut(&page).filter(|c| !c.loading && c.error.is_none()) {
            let row = position.filter(|_| c.reorderable(self.me_id.as_deref()));
            let place = c.put(row.unwrap_or(c.all.len()), items);
            position = row.map(|_| place);
        }
        self.songs_added(id.as_str(), &uris);
        let msg = match (toast, uris.len()) {
            (false, _) => String::new(),
            (true, 1) => format!("Added to {name}"),
            (true, n) => format!("Added {n} songs to {name}"),
        };
        if self.demo {
            if toast {
                self.toast(msg);
            }
            return Task::none();
        }
        let core = self.core.clone();
        let id = id.as_str().to_string();
        Task::perform(async move { core.web.add_to_playlist(&id, &uris, position).await.map(|_| msg).map_err(err) }, applied_to(page))
    }

    fn drop_on(&mut self, payload: Payload, target: Target) -> Task<Message> {
        if matches!(target, Target::Queue(..)) {
            return self.queue_drop(payload, target);
        }
        // A queue row dropped elsewhere is just its song.
        let payload = match payload {
            Payload::Queue { uri, label, .. } => Payload::Tracks { uris: vec![uri], label, from: None },
            p => p,
        };
        let me = self.me_id.clone();
        match (payload, target) {
            // Reordering inside one playlist.
            (Payload::Tracks { from: Some((from_page, from)), .. }, Target::Row(page, to)) if from_page == page => {
                let Some(c) = self.collections.get_mut(&page).filter(|c| c.reorderable(me.as_deref())) else { return Task::none() };
                let Some((from, to)) = c.shift(from, to) else { return Task::none() };
                if self.demo {
                    return Task::none();
                }
                let core = self.core.clone();
                let id = c.id.clone();
                Task::perform(async move { core.web.reorder_playlist(&id, from, to).await.map(|_| String::new()).map_err(err) }, applied_to(page))
            }
            (Payload::Tracks { uris, .. }, Target::Row(page, to)) => {
                let items = self.items_for(&uris);
                self.add_items(page, items, Some(to))
            }
            (Payload::Tracks { uris, .. }, Target::Playlist(id)) => {
                let Some(sid) = Sid::new(&id) else { return Task::none() };
                let items = self.items_for(&uris);
                self.add_items(Page::Playlist(sid), items, None)
            }
            (Payload::Tracks { uris, .. }, Target::Liked) => {
                let items = self.items_for(&uris);
                self.set_liked(items, true, true)
            }
            // Handled above: drops on the queue, and queue rows (now songs).
            (Payload::Tracks { .. }, Target::Queue(..)) | (Payload::Queue { .. }, _) => Task::none(),
            (Payload::Collection { kind, id, name }, Target::Liked) => {
                // An album or playlist on Liked Songs saves it to Your Library.
                let k = kind.api();
                if self.demo {
                    self.toast(format!("Saved {name} to Your Library"));
                    return Task::none();
                }
                let core = self.core.clone();
                Task::perform(async move { core.web.library_set(k, &[id], true).await.map(|_| format!("Saved {name} to Your Library")).map_err(err) }, |r| Message::Lib(Lib::Applied(None, r)))
            }
            (Payload::Collection { kind, id, .. }, target) => {
                let (page, position) = match target {
                    Target::Playlist(pid) => match Sid::new(&pid) {
                        Some(s) => (Page::Playlist(s), None),
                        None => return Task::none(),
                    },
                    Target::Row(page, at) => (page, Some(at)),
                    Target::Liked | Target::Queue(..) => return Task::none(),
                };
                if self.demo {
                    let (_, items) = crate::demo::collection(kind, &id);
                    let items = items.iter().filter_map(|t| to_item(web::entry_track(t), None)).collect();
                    return self.add_items(page, items, position);
                }
                let core = self.core.clone();
                Task::perform(
                    async move { App::collection_uris(&core, kind, &id).await },
                    move |r| match r {
                        Ok(items) => Message::AddItems(page, items, position),
                        Err(e) => Message::Lib(Lib::Applied(None, Err(e))),
                    },
                )
            }
        }
    }

    /// The full items behind dragged URIs (they are on screen somewhere).
    pub(super) fn items_for(&self, uris: &[String]) -> Vec<Item> {
        let q = &self.queue;
        let mut pool = self.home.items.iter().chain(&self.search.songs.items).chain(q.current.iter()).chain(&q.queue).chain(&q.upcoming);
        let mut out = Vec::new();
        let colls: Vec<&Item> = self.collections.values().flat_map(|c| c.all.iter()).chain(self.browse_items()).collect();
        for uri in uris {
            if let Some(i) = pool.by_ref().find(|i| &i.uri == uri).or_else(|| colls.iter().copied().find(|i| &i.uri == uri)) {
                out.push(i.clone());
            }
        }
        out
    }
}

/// Whether one thing is in Your Library (saved or followed). None when Spotify
/// didn't answer, which isn't the same as no.
pub(super) async fn in_library(core: &spotidwid_core::Core, kind: Kind, id: String) -> Option<bool> {
    core.web.library_has(kind, &[id]).await.ok()?.first().copied()
}

/// Playlist descriptions come with a little HTML (links, entities).
pub(super) fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut tag = false;
    for ch in s.chars() {
        match ch {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#x27;", "'").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">")
}

/// What a change to the playlist on `page` came to: if it failed, the page is read again.
pub(super) fn applied_to(page: Page) -> impl FnOnce(Result<String, String>) -> Message + Send + 'static {
    move |r| Message::Lib(Lib::Applied(r.is_err().then_some(page), r))
}

/// A playlist made in the demo, as Spotify would answer.
pub(super) fn demo_playlist(id: String, name: &str) -> Value {
    json!({ "id": id, "uri": "", "name": name, "owner": { "id": "demo", "display_name": "Demo" }, "images": [] })
}

impl App {
    /// Your id, for making a playlist: until it's known, a toast says so.
    pub(super) fn known_me(&mut self) -> Option<String> {
        if self.me_id.is_none() {
            self.toast("Still loading your account, try again in a moment.");
        }
        self.me_id.clone()
    }

    /// The window height a new list starts with, before its first scroll.
    pub(super) fn set_list_heights(&mut self, h: f32) {
        self.list_height = h;
        self.home.height = h;
        self.search.songs.height = h;
        for c in self.collections.values_mut() {
            c.list.height = h;
        }
        self.browse.set_heights(h);
        if self.library.rows.height == 0.0 {
            self.library.rows.height = h;
        }
        if self.library.sidebar.height == 0.0 {
            self.library.sidebar.height = h;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn covers_come_as_big_as_they_are_shown() {
        use std::io::{Read, Write};
        // One address for every size, as Spotify's mixes have.
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(300, 300, image::Rgba([9, 120, 200, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mix/1/en/default", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut one in server.incoming().flatten() {
                let mut asked = [0; 2048];
                let n = one.read(&mut asked).unwrap();
                assert!(asked[..n].starts_with(b"GET /mix/1/en/default HTTP"), "nothing of ours in the address");
                let _ = write!(one, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", png.get_ref().len());
                let _ = one.write_all(png.get_ref());
            }
        });
        let mut covers = crate::covers::Covers::default();
        for (key, px) in [(crate::covers::thumb_url(&url), crate::covers::THUMB_PX), (covers.card_key(&url), covers.card_px())] {
            let made = crate::covers::fetch(reqwest::Client::builder().no_proxy().build().unwrap(), key.clone(), px).await;
            covers.put(key, made);
        }
        let wide = |h: Option<&iced::widget::image::Handle>| if let Some(iced::widget::image::Handle::Rgba { width, .. }) = h { *width } else { 0 };
        assert_eq!((wide(covers.thumb(Some(&url)).as_ref()), wide(covers.card(&url))), (64, 176));
        assert!(covers.card_color(&url).is_some());
    }

    #[test]
    fn album_headers_say_single_ep_or_album() {
        let mut c = Collection::new(EntryKind::Album, "a", 600.0);
        c.album_type = "single".into();
        c.all = vec![Item::default(); 2];
        assert_eq!(c.eyebrow(), "SINGLE");
        c.all = vec![Item::default(); 5];
        assert_eq!(c.eyebrow(), "EP");
        c.album_type = "album".into();
        assert_eq!(c.eyebrow(), "ALBUM");
        let mut p = Collection::new(EntryKind::Playlist, "p", 600.0);
        p.public = true;
        assert_eq!(p.eyebrow(), "PUBLIC PLAYLIST");
    }

    #[test]
    fn editing_a_playlist_that_is_still_loading_keeps_what_it_has() {
        let mut playlist = Collection::new(EntryKind::Playlist, "p", 600.0);
        (playlist.name, playlist.description, playlist.public) = ("Old".into(), "Songs for the road".into(), true);
        // Saved before it is here: only the new name.
        let mut edit = Edit { name: "New ".into(), ..Edit::new(Page::Liked) };
        assert_eq!(edit.changes(true), json!({ "name": "New" }));
        // It arrives while its editor is open: the rest is filled in, what was typed stays.
        edit.fill(&playlist);
        assert_eq!(edit.changes(true), json!({ "name": "New", "description": "Songs for the road", "public": true, "collaborative": false }));
        assert_eq!(edit.changes(false), json!({ "name": "New", "description": "Songs for the road" }));
        // It arrives again, after a change: that stays too.
        (edit.public, edit.description) = (false, String::new());
        edit.fill(&playlist);
        assert_eq!(edit.changes(true), json!({ "name": "New", "description": "", "public": false, "collaborative": false }));
        playlist.apply(&edit.changes(true));
        assert_eq!((playlist.name.as_str(), playlist.description.as_str(), playlist.public), ("New", "", false));
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(long_duration(42 * 60_000), "42 min");
        assert_eq!(long_duration(83 * 60_000 + 5_000), "1 h 23 min");
    }

    #[test]
    fn html_is_stripped_from_descriptions() {
        assert_eq!(strip_html("Songs by <a href=\"x\">Mira</a> &amp; friends"), "Songs by Mira & friends");
    }

    #[test]
    fn cover_is_square_jpeg_under_limit() {
        let img = ::image::RgbImage::from_fn(900, 600, |x, y| ::image::Rgb([(x % 255) as u8, (y % 255) as u8, 128]));
        let mut png = Vec::new();
        ::image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut png), ::image::ImageFormat::Png).unwrap();
        let (jpeg, b64) = encode_cover(&png).unwrap();
        let back = ::image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (640, 640));
        assert!(b64.len() < 250_000);
    }

    #[test]
    fn rows_window_is_bounded() {
        let r = Rows { offset: 560.0, height: 560.0 };
        let w = r.window(1000, 56.0);
        assert!(w.start <= 10 && w.end >= 20 && w.len() < 40, "{w:?}");
        assert_eq!(Rows::default().window(3, 56.0), 0..3);
    }

    #[test]
    fn collection_sorts_and_filters_without_touching_order() {
        let mut c = Collection::new(EntryKind::Playlist, "x", 600.0);
        let item = |name: &str, ms: u32| Item { name: name.into(), uri: format!("spotify:track:{name}"), duration_ms: ms, ..Item::default() };
        c.all = vec![item("b", 3), item("a", 1), item("c", 2)];
        c.added = vec!["2024".into(), "2026".into(), "2025".into()];
        c.sort = TrackSort::Title;
        c.rebuild();
        assert_eq!(c.list.items.iter().map(|i| i.name.as_str()).collect::<String>(), "abc");
        c.sort = TrackSort::Added;
        c.rebuild();
        assert_eq!(c.list.items.iter().map(|i| i.name.as_str()).collect::<String>(), "acb");
        c.sort = TrackSort::Custom;
        c.filter = "c".into();
        c.rebuild();
        assert_eq!(c.list.items.len(), 1);
        assert_eq!(c.all.len(), 3);
    }

    #[test]
    fn places_count_the_entries_a_page_cannot_show() {
        let entry = |n: &str| json!({ "track": { "uri": format!("spotify:track:{n}"), "name": n, "id": n } });
        let local = json!({ "track": { "uri": "spotify:local:x", "is_local": true, "id": null } });
        let order = |c: &Collection| c.all.iter().map(|i| i.name.clone()).collect::<String>();
        let mut c = Collection::new(EntryKind::Playlist, "x", 600.0);
        c.fill(&[local.clone(), entry("a"), entry("b"), local, entry("c")]);
        assert_eq!((order(&c).as_str(), c.hidden.as_slice()), ("abc", [0, 3].as_slice()));
        // The last song to the top: Spotify's entry 4, before its entry 1.
        assert_eq!(c.shift(2, 0), Some((4, 1)));
        assert_eq!((order(&c).as_str(), c.hidden.as_slice()), ("cab", [0, 4].as_slice()));
        // And back to the end, behind the second local file.
        assert_eq!(c.shift(0, 3), Some((1, 5)));
        assert_eq!((order(&c).as_str(), c.hidden.as_slice()), ("abc", [0, 3].as_slice()));
        assert_eq!(c.put(1, vec![Item { name: "x".into(), uri: "spotify:track:x".into(), ..Item::default() }]), 2);
        assert_eq!((order(&c).as_str(), c.hidden.as_slice()), ("axbc", [0, 4].as_slice()));
        c.take_out(|uri| uri == "spotify:track:a");
        assert_eq!((order(&c).as_str(), c.hidden.as_slice()), ("xbc", [0, 3].as_slice()));
        // Dropped where it was: nothing to tell Spotify.
        assert_eq!((c.shift(1, 1), c.shift(1, 2), c.shift(9, 0)), (None, None, None));
    }

    #[test]
    fn songs_come_and_go_with_the_dates_they_were_added() {
        let mut c = Collection::new(EntryKind::Playlist, "x", 600.0);
        let item = |name: &str| Item { name: name.into(), uri: format!("spotify:track:{name}"), ..Item::default() };
        c.all = vec![item("a"), item("b"), item("a"), item("c")];
        c.added = vec!["1".into(), "2".into(), "3".into(), "4".into()];
        // Every copy goes, as on Spotify.
        c.take_out(|uri| uri == "spotify:track:a");
        assert_eq!(c.added, ["2", "4"]);
        assert_eq!(c.list.items.len(), 2);
        c.put(0, vec![item("x"), item("y")]);
        assert_eq!(c.all.iter().map(|i| i.name.as_str()).collect::<String>(), "xybc");
        assert_eq!((c.added.len(), c.added[2].as_str()), (4, "2"));
        // Dates that never came don't take the page down.
        c.added.truncate(1);
        c.take_out(|uri| uri == "spotify:track:c");
        assert_eq!(c.all.len(), 3);
    }
}
