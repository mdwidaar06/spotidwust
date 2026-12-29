//! Artist and podcast pages, Your Episodes and Your top music.
//!
//! The same efficiency rules as the rest of the app: episode lists are
//! virtualised (their rows are taller, so the list carries its own row
//! height), covers load only for what is on screen, and whether an episode is
//! saved is asked only for the rows on screen. Headers scroll with the rows;
//! a sensor in the view reports their height, so virtualisation and keyboard
//! navigation know where the rows start.
use super::library::{in_library, strip_html, Entry, EntryKind, Lib};
use super::{err, App, Message, Page, Sid, TrackList};
use iced::Task;
use serde_json::{json, Value};
use spotidwid_core::queue::Item;
use spotidwid_core::web::{self, img, to_item, Kind};
use spotidwid_core::Transport;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Episode rows: cover, title, two lines of description and a footer.
pub const EPISODE_ROW: f32 = 128.0;
/// Rows that stand in for the popular songs while they load.
pub const POPULAR: usize = 5;
/// Episodes of a podcast, and saved episodes, fetched at most.
const MAX_EPISODES: usize = 500;
/// Albums and singles whose songs make up an artist shuffle.
const SHUFFLE_RELEASES: usize = 10;
/// Cards in an opened discography or top artists grid, at most.
pub const GRID_MAX: usize = 120;

// --- Formatting ----------------------------------------------------------------

/// 1234567 → "1,234,567".
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// "1 song", "12 songs", from a number already written out.
fn counted(n: String, word: &str) -> String {
    let s = if n == "1" { "" } else { "s" };
    format!("{n} {word}{s}")
}

/// "1,234,567 followers", "1 follower".
pub fn followers(n: u64) -> String {
    counted(grouped(n), "follower")
}

/// "1 song", "12 songs".
pub fn songs(n: u32) -> String {
    counted(n.to_string(), "song")
}

/// "1 episode", "86 episodes".
pub fn episode_count(n: u64) -> String {
    counted(grouped(n), "episode")
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A Spotify date ("2026-11-20", "2026-11" or "2026") as "20 Nov 2026",
/// "Nov 2026" or "2026". With `this_year`, a date in that year drops it.
fn date(d: &str, this_year: Option<i32>) -> String {
    let mut parts = d.split('-');
    let year = parts.next().unwrap_or_default();
    let Some(month) = parts.next().and_then(|m| m.parse::<usize>().ok()).filter(|m| (1..=12).contains(m)) else {
        return year.to_string();
    };
    let day = parts.next().and_then(|d| d.get(..2)?.parse::<u32>().ok()).filter(|d| *d > 0);
    let mut out = match day {
        Some(day) => format!("{day} {}", MONTHS[month - 1]),
        None => MONTHS[month - 1].to_string(),
    };
    let same_year = day.is_some() && this_year.is_some_and(|t| year.parse::<i32>().ok() == Some(t));
    if !same_year && !year.is_empty() {
        out.push(' ');
        out.push_str(year);
    }
    out
}

/// "20 Nov 2026", "Nov 2026" or "2026", as precise as Spotify knows it.
pub fn release_date(d: &str) -> String {
    date(d, None)
}

/// "14 Dec" this year, "14 Dec 2025" before.
pub fn episode_date(d: &str, this_year: i32) -> String {
    date(d, Some(this_year))
}

pub fn this_year() -> i32 {
    use chrono::Datelike;
    chrono::Local::now().year()
}

/// "12 min left", "1 h 5 min left".
pub fn time_left(duration_ms: u32, resume_ms: u32) -> String {
    let min = (duration_ms.saturating_sub(resume_ms) as u64).div_ceil(60_000).max(1);
    match (min / 60, min % 60) {
        (0, m) => format!("{m} min left"),
        (h, 0) => format!("{h} h left"),
        (h, m) => format!("{h} h {m} min left"),
    }
}

/// Plain text on one line: descriptions come with HTML and line breaks, and
/// rows show only the first lines anyway.
fn plain(s: &str, max_chars: usize) -> String {
    let text = strip_html(s);
    let mut out = String::with_capacity(text.len().min(max_chars + 8));
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.len() >= max_chars {
            out.push('…');
            break;
        }
    }
    out
}

fn images_json(url: &Option<String>) -> Value {
    match url {
        Some(u) => json!([{ "url": u, "width": 300 }]),
        None => json!([]),
    }
}

// --- Discography ---------------------------------------------------------------

/// Discography sections, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Album,
    Single,
    Compilation,
    AppearsOn,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Album, Group::Single, Group::Compilation, Group::AppearsOn];
    pub fn label(self) -> &'static str {
        match self {
            Group::Album => "Albums",
            Group::Single => "Singles and EPs",
            Group::Compilation => "Compilations",
            Group::AppearsOn => "Appears on",
        }
    }
    /// `album_group` says how a release relates to the artist (it is missing
    /// from some answers); `album_type` says what it is.
    fn of(v: &Value) -> Group {
        let group = v["album_group"].as_str().filter(|g| !g.is_empty()).or(v["album_type"].as_str()).unwrap_or("album");
        match group {
            "single" | "ep" => Group::Single,
            "compilation" => Group::Compilation,
            "appears_on" => Group::AppearsOn,
            _ => Group::Album,
        }
    }
}

/// What a release is called on its card. Spotify sends EPs as singles.
pub fn release_label(album_type: &str, tracks: u32) -> &'static str {
    match album_type {
        "single" if tracks >= 4 => "EP",
        "single" => "Single",
        "ep" => "EP",
        "compilation" => "Compilation",
        _ => "Album",
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub id: String,
    pub name: String,
    pub group: Group,
    /// "Album", "Single", "EP" or "Compilation".
    pub label: &'static str,
    /// As Spotify sends it: "2026-11-20", "2026-11" or "2026".
    pub date: String,
    /// A cover around 300 px; cards use the 64 px thumbnail of it.
    pub image: Option<String>,
    pub tracks: u32,
}

impl Release {
    pub fn from_json(v: &Value) -> Option<Release> {
        let tracks = v["total_tracks"].as_u64().unwrap_or(0) as u32;
        Some(Release {
            id: v["id"].as_str().filter(|id| !id.is_empty())?.to_string(),
            name: v["name"].as_str().unwrap_or_default().to_string(),
            group: Group::of(v),
            label: release_label(v["album_type"].as_str().unwrap_or("album"), tracks),
            date: v["release_date"].as_str().unwrap_or_default().to_string(),
            image: img(&v["images"], 300),
            tracks,
        })
    }
    pub fn year(&self) -> &str {
        self.date.get(..4).unwrap_or(&self.date)
    }
    pub fn thumb(&self) -> Option<String> {
        self.image.as_deref().map(crate::covers::thumb_url)
    }
    pub fn page(&self) -> Option<Page> {
        Sid::new(&self.id).map(Page::Album)
    }
    /// "2026 · Single".
    pub fn sub(&self) -> String {
        if self.year().is_empty() {
            self.label.to_string()
        } else {
            format!("{} · {}", self.year(), self.label)
        }
    }
    /// The album as lists elsewhere hold it.
    pub fn entry(&self) -> Entry {
        Entry {
            kind: EntryKind::Album,
            id: self.id.clone(),
            name: self.name.clone(),
            sub: self.sub(),
            creator: String::new(),
            image: self.image.clone(),
            owner_id: None,
            collaborative: false,
            snapshot: None,
        }
    }
    /// Enough of the album for songs fetched without one.
    fn album_json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "images": images_json(&self.image) })
    }
}

/// Releases in discography sections, newest first, empty sections left out.
/// Spotify lists some releases twice (markets, re-issues with the same
/// name); the newest copy stays.
pub fn discography(releases: &[Release]) -> Vec<(Group, Vec<usize>)> {
    let mut order: Vec<usize> = (0..releases.len()).collect();
    order.sort_by(|&a, &b| releases[b].date.cmp(&releases[a].date));
    Group::ALL
        .iter()
        .filter_map(|&g| {
            let mut seen = HashSet::new();
            let list: Vec<usize> = order.iter().copied().filter(|&i| releases[i].group == g && seen.insert(releases[i].name.to_lowercase())).collect();
            (!list.is_empty()).then_some((g, list))
        })
        .collect()
}

/// The newest of the artist's own albums, singles and EPs.
pub fn latest(releases: &[Release]) -> Option<usize> {
    (0..releases.len()).filter(|&i| matches!(releases[i].group, Group::Album | Group::Single)).max_by(|&a, &b| releases[a].date.cmp(&releases[b].date))
}

// --- Artist pages --------------------------------------------------------------

#[derive(Debug)]
pub struct ArtistPage {
    pub id: String,
    pub uri: String,
    pub name: String,
    /// The header picture (about 640 px) and the smaller one Your Library uses.
    pub image: Option<String>,
    small: Option<String>,
    pub followers: u64,
    pub genres: Vec<String>,
    pub loading: bool,
    pub error: Option<String>,
    /// Popular songs, up to ten.
    pub top: TrackList,
    pub releases: Vec<Release>,
    pub groups: Vec<(Group, Vec<usize>)>,
    pub latest: Option<usize>,
    pub releases_loading: bool,
    pub releases_error: Option<String>,
    /// Discography sections opened with "Show all".
    pub expanded: Vec<Group>,
    /// Unknown until Spotify answers.
    pub following: Option<bool>,
    /// Gathering songs for a shuffle.
    pub shuffling: bool,
}

impl ArtistPage {
    fn new(id: &str, height: f32, top: f32) -> Self {
        ArtistPage {
            id: id.to_string(),
            uri: format!("spotify:artist:{id}"),
            name: String::new(),
            image: None,
            small: None,
            followers: 0,
            genres: Vec::new(),
            loading: true,
            error: None,
            top: TrackList { loading: true, height, top, ..TrackList::default() },
            releases: Vec::new(),
            groups: Vec::new(),
            latest: None,
            releases_loading: true,
            releases_error: None,
            expanded: Vec::new(),
            following: None,
            shuffling: false,
        }
    }
}

// --- Episodes --------------------------------------------------------------------

/// What an episode row shows besides the queue item.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EpisodeInfo {
    /// Its place in Spotify's answer, to keep ties in order when sorting.
    pos: usize,
    pub date: String,
    pub description: String,
    pub resume_ms: u32,
    pub played: bool,
    /// In Your Episodes; `None` until known.
    pub saved: Option<bool>,
}

impl EpisodeInfo {
    pub fn from_json(e: &Value, pos: usize) -> EpisodeInfo {
        let description = e["description"].as_str().filter(|d| !d.is_empty()).or(e["html_description"].as_str()).unwrap_or_default();
        EpisodeInfo {
            pos,
            date: e["release_date"].as_str().unwrap_or_default().to_string(),
            description: plain(description, 320),
            resume_ms: e["resume_point"]["resume_position_ms"].as_u64().unwrap_or(0) as u32,
            played: e["resume_point"]["fully_played"].as_bool().unwrap_or(false),
            saved: None,
        }
    }
    /// How far you got (0..1), when you started and haven't finished.
    pub fn progress(&self, duration_ms: u32) -> Option<f32> {
        (!self.played && self.resume_ms > 0 && duration_ms > 0).then(|| (self.resume_ms as f32 / duration_ms as f32).clamp(0.0, 1.0))
    }
    /// Where playback starts: where you left off, unless you finished.
    pub fn start_ms(&self) -> u32 {
        if self.played {
            0
        } else {
            self.resume_ms
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Newest,
    Oldest,
}

/// Newest (or oldest) first by release date; episodes from the same day keep
/// Spotify's order, the other way round for oldest first.
pub fn sort_episodes(mut rows: Vec<(Item, EpisodeInfo)>, order: Order) -> Vec<(Item, EpisodeInfo)> {
    match order {
        Order::Newest => rows.sort_by(|a, b| b.1.date.cmp(&a.1.date).then(a.1.pos.cmp(&b.1.pos))),
        Order::Oldest => rows.sort_by(|a, b| a.1.date.cmp(&b.1.date).then(b.1.pos.cmp(&a.1.pos))),
    }
    rows
}

/// A list of episodes: a podcast's, or Your Episodes.
#[derive(Debug)]
pub struct Episodes {
    /// Details of each row, in the same order as `list.items`.
    pub info: Vec<EpisodeInfo>,
    pub list: TrackList,
    /// `None` keeps Spotify's order (Your Episodes: last saved first).
    pub order: Option<Order>,
    /// Asking Spotify which rows on screen are saved.
    checking: bool,
}

impl Episodes {
    fn new(height: f32, top: f32, order: Option<Order>) -> Self {
        Episodes { info: Vec::new(), list: TrackList { height, top, row_height: EPISODE_ROW, ..TrackList::default() }, order, checking: false }
    }

    fn set(&mut self, rows: Vec<(Item, EpisodeInfo)>) {
        let rows = match self.order {
            Some(order) => sort_episodes(rows, order),
            None => rows,
        };
        (self.list.items, self.info) = rows.into_iter().unzip();
        self.list.loading = false;
        self.list.error = None;
        self.list.selected = None;
        self.list.hovered = None;
    }

    fn reorder(&mut self, order: Order) {
        if self.order == Some(order) {
            return;
        }
        self.order = Some(order);
        let rows = std::mem::take(&mut self.list.items).into_iter().zip(std::mem::take(&mut self.info)).collect();
        self.set(rows);
    }

    pub fn index_of(&self, uri: &str) -> Option<usize> {
        self.list.items.iter().position(|i| i.uri == uri)
    }

    fn mark(&mut self, uri: &str, saved: bool) {
        if let Some(i) = self.index_of(uri) {
            self.info[i].saved = Some(saved);
        }
    }

    /// Rows still saved (removed ones stay until the page is opened again,
    /// so a slip can be undone).
    pub fn saved_count(&self) -> usize {
        self.info.iter().filter(|i| i.saved != Some(false)).count()
    }
}

// --- Podcast pages ---------------------------------------------------------------

#[derive(Debug)]
pub struct ShowPage {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub publisher: String,
    pub description: String,
    pub image: Option<String>,
    small: Option<String>,
    pub total: u64,
    pub loading: bool,
    pub error: Option<String>,
    pub following: Option<bool>,
    /// The whole description is shown.
    pub about: bool,
    pub episodes: Episodes,
}

impl ShowPage {
    fn new(id: &str, height: f32, top: f32) -> Self {
        ShowPage {
            id: id.to_string(),
            uri: format!("spotify:show:{id}"),
            name: String::new(),
            publisher: String::new(),
            description: String::new(),
            image: None,
            small: None,
            total: 0,
            loading: true,
            error: None,
            following: None,
            about: false,
            episodes: Episodes::new(height, top, Some(Order::Newest)),
        }
    }
}

// --- Your top music --------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Range {
    #[default]
    Short,
    Medium,
    Long,
}

impl Range {
    pub const ALL: [Range; 3] = [Range::Short, Range::Medium, Range::Long];
    pub fn label(self) -> &'static str {
        match self {
            Range::Short => "Last 4 weeks",
            Range::Medium => "Last 6 months",
            Range::Long => "Last year",
        }
    }
    pub fn api(self) -> &'static str {
        match self {
            Range::Short => "short_term",
            Range::Medium => "medium_term",
            Range::Long => "long_term",
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

/// Top songs and artists for one time range, kept once loaded.
#[derive(Debug, Default)]
pub struct TopRange {
    pub artists: Vec<Entry>,
    pub songs: Vec<Item>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
}

#[derive(Debug, Default)]
pub struct TopPage {
    /// The chosen range, kept while the app runs.
    pub range: Range,
    pub ranges: [TopRange; 3],
    /// The chosen range's songs.
    pub list: TrackList,
    /// Every top artist is shown, not just a row of them.
    pub all_artists: bool,
}

impl TopPage {
    pub fn current(&self) -> &TopRange {
        &self.ranges[self.range.index()]
    }
}

// --- State and messages ----------------------------------------------------------

#[derive(Debug)]
pub struct State {
    /// Artist and podcast pages visited this session.
    pub artists: HashMap<Page, ArtistPage>,
    pub shows: HashMap<Page, ShowPage>,
    /// Your Episodes.
    pub saved: Episodes,
    pub saved_loaded: bool,
    pub top: TopPage,
    /// Header heights last measured on artist, podcast and top music pages:
    /// a new page starts from them, so its rows are placed right before the
    /// header is measured again.
    heads: [f32; 4],
    /// What Spotify has on Home for you.
    pub shelves: Shelves,
}

/// Home's shelves of cards: what Spotify makes for you, your mixes, new releases.
#[derive(Debug, Default)]
pub struct Shelves {
    pub list: Vec<Shelf>,
    pub loading: bool,
    pub error: Option<String>,
    /// When they were last asked for.
    asked: Option<Instant>,
    /// The built-in player has started, or failed to: nothing to wait for.
    pub(super) may_ask: bool,
}

#[derive(Debug)]
pub struct Shelf {
    pub name: &'static str,
    pub cards: Vec<Entry>,
    pub open: bool,
}

/// Spotify changes its mixes a few times a day: old ones are asked for again when Home opens.
const SHELVES_LAST: Duration = Duration::from_secs(30 * 60);

impl Shelves {
    fn of(found: &spotidwid_core::home::Shelves) -> Vec<Shelf> {
        // A mix says who is in it, as on Spotify's Home.
        let mix = |p: &Value| {
            let entry = Entry::from_playlist(p)?;
            let about = plain(p["description"].as_str().unwrap_or_default(), 120);
            Some(if about.is_empty() { entry } else { Entry { sub: about, ..entry } })
        };
        let of = |list: &[Value], read: &dyn Fn(&Value) -> Option<Entry>| list.iter().filter_map(read).collect::<Vec<_>>();
        let all = [("Made for you", of(&found.made_for_you, &mix)), ("Your top mixes", of(&found.top_mixes, &mix)), ("New releases", of(&found.new_releases, &Entry::from_album))];
        all.into_iter().filter(|(_, cards)| !cards.is_empty()).map(|(name, cards)| Shelf { name, cards, open: false }).collect()
    }
}

impl Default for State {
    fn default() -> Self {
        State { artists: HashMap::new(), shows: HashMap::new(), saved: Episodes::new(0.0, 0.0, None), saved_loaded: false, top: TopPage::default(), heads: [0.0; 4], shelves: Shelves::default() }
    }
}

impl State {
    pub(super) fn set_heights(&mut self, h: f32) {
        for a in self.artists.values_mut() {
            a.top.height = h;
        }
        for s in self.shows.values_mut() {
            s.episodes.list.height = h;
        }
        self.saved.list.height = h;
        self.top.list.height = h;
    }
}

fn head_slot(page: Page) -> Option<usize> {
    match page {
        Page::Artist(_) => Some(0),
        Page::Show(_) => Some(1),
        Page::Top => Some(2),
        Page::Home => Some(3),
        _ => None,
    }
}

fn saved_message(save: bool) -> &'static str {
    if save {
        "Saved to Your Episodes"
    } else {
        "Removed from Your Episodes"
    }
}

#[derive(Debug, Clone)]
pub enum Browse {
    // Artist pages
    ArtistInfo(Page, Result<Value, String>),
    ArtistTop(Page, Result<Vec<Item>, String>),
    ArtistReleases(Page, Result<Vec<Value>, String>),
    ShowAll(Page, Group),
    Pool(Page, Result<Vec<Item>, String>),
    // Artist and podcast pages
    Follow(Page),
    /// Whether you follow this artist or podcast; None when Spotify didn't say.
    Following(Page, Option<bool>),
    Followed(Page, bool, Result<(), String>),
    // Podcast pages and Your Episodes
    ShowLoaded(Page, Result<(Value, Vec<Value>), String>),
    About(Page),
    Order(Page, Order),
    SaveEpisode(Page, usize),
    EpisodeSaved(String, bool, Result<(), String>),
    SavedState(Page, Vec<String>, Result<Vec<bool>, String>),
    SavedEpisodes(Result<Vec<Value>, String>),
    LinkEpisode(Result<Value, String>),
    // Your top music
    Range(Range),
    Top(Range, Result<(Value, Value), String>),
    AllArtists,
    // Every page here
    /// The header play button (or shuffle).
    Play(Page, bool),
    Scrolled(Page, iced::widget::scrollable::Viewport),
    /// The header above the rows was measured.
    Measured(Page, f32),
    DemoPlay(Page, usize),
    Retry(Page),
    /// Spotify's shelves for Home, and one of them opened or closed.
    Shelves(Result<spotidwid_core::home::Shelves, String>),
    AllOf(usize),
}

impl From<Browse> for Message {
    fn from(b: Browse) -> Self {
        Message::Browse(b)
    }
}

// --- Update ----------------------------------------------------------------------

impl App {
    pub(super) fn browse_list(&self, page: Page) -> Option<&TrackList> {
        match page {
            Page::Artist(_) => self.browse.artists.get(&page).map(|a| &a.top),
            Page::Top => Some(&self.browse.top.list),
            _ => self.episodes(page).map(|e| &e.list),
        }
    }

    pub(super) fn browse_list_mut(&mut self, page: Page) -> Option<&mut TrackList> {
        match page {
            Page::Artist(_) => self.browse.artists.get_mut(&page).map(|a| &mut a.top),
            Page::Top => Some(&mut self.browse.top.list),
            _ => self.episodes_mut(page).map(|e| &mut e.list),
        }
    }

    /// The episodes of a podcast page, or Your Episodes.
    pub fn episodes(&self, page: Page) -> Option<&Episodes> {
        match page {
            Page::Show(_) => self.browse.shows.get(&page).map(|s| &s.episodes),
            Page::Episodes => Some(&self.browse.saved),
            _ => None,
        }
    }

    fn episodes_mut(&mut self, page: Page) -> Option<&mut Episodes> {
        match page {
            Page::Show(_) => self.browse.shows.get_mut(&page).map(|s| &mut s.episodes),
            Page::Episodes => Some(&mut self.browse.saved),
            _ => None,
        }
    }

    /// Songs and episodes on these pages, for dropping them on a playlist.
    pub(super) fn browse_items(&self) -> impl Iterator<Item = &Item> + '_ {
        let b = &self.browse;
        b.artists
            .values()
            .flat_map(|a| a.top.items.iter())
            .chain(b.shows.values().flat_map(|s| s.episodes.list.items.iter()))
            .chain(b.saved.list.items.iter())
            .chain(b.top.ranges.iter().flat_map(|r| r.songs.iter()))
    }

    /// Whether an episode is in Your Episodes, when that is known.
    pub fn episode_saved(&self, uri: &str) -> Option<bool> {
        let b = &self.browse;
        std::iter::once(&b.saved).chain(b.shows.values().map(|s| &s.episodes)).find_map(|e| e.index_of(uri).and_then(|i| e.info[i].saved))
    }

    /// The page's songs or episodes are what is playing: its play button pauses.
    pub fn context_is(&self, page: Page) -> bool {
        let Some(list) = self.list(page) else { return false };
        // On Soloist and other devices an artist's songs play as songs, from nowhere in particular.
        if let (Page::Artist(_), Some(_), None, Some(now)) = (page, &self.ctl.devices.remote, &self.queue.context_uri, &self.queue.current) {
            return list.items.iter().any(|song| song.uri == now.uri);
        }
        match &list.uri {
            Some(uri) if !uri.is_empty() => self.queue.context_uri.as_deref() == Some(uri.as_str()),
            _ => self.queue.context_uri.is_none() && list.name.is_some() && self.queue.context_name == list.name,
        }
    }

    pub(super) fn load_browse(&mut self, page: Page) -> Task<Message> {
        match page {
            Page::Artist(id) => self.load_artist(page, id),
            Page::Show(id) => self.load_show(page, id),
            Page::Episodes => self.load_saved(true),
            Page::Top => self.load_top(self.browse.top.range),
            _ => Task::none(),
        }
    }

    fn load_artist(&mut self, page: Page, id: Sid) -> Task<Message> {
        // Coming back to one whose albums didn't load tries again.
        if self.browse.artists.get(&page).is_some_and(|a| !a.releases_loading && a.releases_error.is_some()) {
            self.browse.artists.remove(&page);
        }
        if let Some(a) = self.browse.artists.get(&page) {
            let following = if a.following.is_none() { self.ask_following(page, Kind::Artist, id) } else { Task::none() };
            return Task::batch([self.visible_covers(page), self.artist_covers(page), following]);
        }
        let mut a = ArtistPage::new(id.as_str(), self.list_height, self.browse.heads[0]);
        if self.demo {
            a.following = Some(self.library.lists[2].iter().any(|e| e.id == id.as_str()));
            self.browse.artists.insert(page, a);
            let (info, top, releases) = crate::demo::artist(id.as_str());
            return Task::batch([
                self.browse_update(Browse::ArtistInfo(page, Ok(info))),
                self.browse_update(Browse::ArtistTop(page, Ok(top.iter().filter_map(|t| to_item(t, None)).collect()))),
                self.browse_update(Browse::ArtistReleases(page, Ok(releases))),
            ]);
        }
        self.browse.artists.insert(page, a);
        let following = self.ask_following(page, Kind::Artist, id);
        let (c1, c2) = (self.core.clone(), self.core.clone());
        let (i1, i2) = (id.as_str().to_string(), id.as_str().to_string());
        Task::batch([
            Task::perform(async move { c1.web.artist(&i1).await.map_err(err) }, move |r| Message::Browse(Browse::ArtistInfo(page, r))),
            Task::perform(async move { c2.releases(&i2).await.map_err(err) }, move |r| Message::Browse(Browse::ArtistReleases(page, r))),
            following,
        ])
    }

    /// Asks whether you follow an artist or a podcast. Without an answer its
    /// button waits, and it's asked again when you come back.
    fn ask_following(&self, page: Page, kind: Kind, id: Sid) -> Task<Message> {
        if self.demo {
            return Task::none();
        }
        let (core, id) = (self.core.clone(), id.as_str().to_string());
        Task::perform(async move { in_library(&core, kind, id).await }, move |f| Message::Browse(Browse::Following(page, f)))
    }

    fn load_show(&mut self, page: Page, id: Sid) -> Task<Message> {
        if let Some(s) = self.browse.shows.get(&page) {
            let following = if s.following.is_none() { self.ask_following(page, Kind::Show, id) } else { Task::none() };
            return Task::batch([self.show_covers(page), self.check_saved(page), following]);
        }
        let mut s = ShowPage::new(id.as_str(), self.list_height, self.browse.heads[1]);
        if self.demo {
            s.following = Some(self.library.lists[3].iter().any(|e| e.id == id.as_str()));
            self.browse.shows.insert(page, s);
            let (info, episodes) = crate::demo::show(id.as_str());
            return self.browse_update(Browse::ShowLoaded(page, Ok((info, episodes))));
        }
        self.browse.shows.insert(page, s);
        let following = self.ask_following(page, Kind::Show, id);
        let (c1, i1) = (self.core.clone(), id.as_str().to_string());
        Task::batch([
            Task::perform(
                async move {
                    let (info, episodes) = tokio::join!(c1.web.show(&i1), c1.web.show_episodes(&i1, MAX_EPISODES));
                    Ok::<_, String>((info.map_err(err)?, episodes.map_err(err)?))
                },
                move |r| Message::Browse(Browse::ShowLoaded(page, r)),
            ),
            following,
        ])
    }

    /// Your Episodes loads once. Episodes removed since you last looked leave
    /// the list when you come back (`visit`).
    fn load_saved(&mut self, visit: bool) -> Task<Message> {
        if self.browse.saved_loaded {
            let eps = &mut self.browse.saved;
            if visit && eps.info.iter().any(|i| i.saved == Some(false)) {
                let rows = std::mem::take(&mut eps.list.items).into_iter().zip(std::mem::take(&mut eps.info)).filter(|(_, i)| i.saved != Some(false)).collect();
                eps.set(rows);
            }
            return self.show_covers(Page::Episodes);
        }
        self.browse.saved_loaded = true;
        self.browse.saved.list.loading = true;
        self.browse.saved.list.error = None;
        if self.demo {
            return self.browse_update(Browse::SavedEpisodes(Ok(crate::demo::saved_episodes())));
        }
        let core = self.core.clone();
        Task::perform(async move { core.web.saved_episodes().await.map_err(err) }, |r| Message::Browse(Browse::SavedEpisodes(r)))
    }

    fn load_top(&mut self, range: Range) -> Task<Message> {
        let slot = &mut self.browse.top.ranges[range.index()];
        if slot.loaded || slot.loading {
            return self.top_covers();
        }
        slot.loading = true;
        slot.error = None;
        self.show_top();
        if self.demo {
            let (songs, artists) = crate::demo::top(range.api());
            return self.browse_update(Browse::Top(range, Ok((songs, artists))));
        }
        let core = self.core.clone();
        Task::perform(
            async move {
                let (songs, artists) = tokio::join!(core.web.top_tracks(range.api(), 50), core.web.top_artists(range.api(), 50));
                Ok::<_, String>((songs.map_err(err)?, artists.map_err(err)?))
            },
            move |r| Message::Browse(Browse::Top(range, r)),
        )
    }

    /// Shows the chosen range's songs in the list.
    fn show_top(&mut self) {
        let t = &mut self.browse.top;
        let r = &t.ranges[t.range.index()];
        t.list.items = r.songs.clone();
        t.list.loading = r.loading;
        t.list.error = r.error.clone();
        t.list.name = Some(format!("Your top songs · {}", t.range.label()));
        t.list.uri = None;
        t.list.selected = None;
        t.list.hovered = None;
    }

    // --- Covers --------------------------------------------------------------

    /// Cards that can fit across the window: enough covers to prefetch for a shelf.
    fn cards_fit(&self) -> usize {
        ((self.window_size.width / 140.0).ceil() as usize).clamp(4, 20)
    }

    fn covers_for(&mut self, urls: Vec<String>) -> Task<Message> {
        Task::batch(urls.iter().map(|u| self.card_cover(u)).collect::<Vec<_>>())
    }

    /// The artist picture, the latest release and the discography cards on show.
    fn artist_covers(&mut self, page: Page) -> Task<Message> {
        let fit = self.cards_fit();
        let Some(a) = self.browse.artists.get(&page) else { return Task::none() };
        let mut urls: Vec<String> = a.image.iter().cloned().collect();
        urls.extend(a.latest.and_then(|l| a.releases[l].image.clone()));
        for (g, list) in &a.groups {
            let n = if a.expanded.contains(g) { GRID_MAX } else { fit };
            urls.extend(list.iter().take(n).filter_map(|&i| a.releases[i].image.clone()));
        }
        self.covers_for(urls)
    }

    /// A podcast's picture and the covers of the episode rows on screen.
    fn show_covers(&mut self, page: Page) -> Task<Message> {
        let mut urls: Vec<String> = self.browse.shows.get(&page).and_then(|s| s.image.clone()).into_iter().collect();
        if let Some(e) = self.episodes(page) {
            urls.extend(e.list.items[e.list.window()].iter().filter_map(|i| i.image.clone()));
        }
        self.covers_for(urls)
    }

    /// Top artists on show and the songs on screen.
    fn top_covers(&mut self) -> Task<Message> {
        let fit = self.cards_fit();
        let t = &self.browse.top;
        let n = if t.all_artists { GRID_MAX } else { fit };
        let urls = t.current().artists.iter().take(n).filter_map(|e| e.image.clone()).collect();
        Task::batch([self.covers_for(urls), self.visible_covers(Page::Top)])
    }

    pub(super) fn browse_covers(&mut self, page: Page) -> Task<Message> {
        match page {
            Page::Artist(_) => Task::batch([self.visible_covers(page), self.artist_covers(page)]),
            Page::Show(_) | Page::Episodes => self.show_covers(page),
            Page::Top => self.top_covers(),
            Page::Home => Task::batch([self.visible_covers(page), self.shelf_covers()]),
            _ => Task::none(),
        }
    }

    fn shelf_covers(&mut self) -> Task<Message> {
        let fit = self.cards_fit();
        let shown = self.browse.shelves.list.iter().flat_map(|s| s.cards.iter().take(if s.open { GRID_MAX } else { fit }));
        let urls = shown.filter_map(|e| e.image.clone()).collect();
        self.covers_for(urls)
    }

    /// Asks for Home's shelves, unless they are here and fresh.
    pub(super) fn load_shelves(&mut self) -> Task<Message> {
        let s = &mut self.browse.shelves;
        if s.loading || s.error.is_none() && s.asked.is_some_and(|at| at.elapsed() < SHELVES_LAST) {
            return self.shelf_covers();
        }
        if self.demo {
            s.asked = Some(Instant::now());
            return self.browse_update(Browse::Shelves(Ok(crate::demo::shelves())));
        }
        // The built-in player is about to connect, and one connection will do.
        let starting = self.engine.engine != super::engine::Engine::Soloist && !self.auth.engine_ready && !s.may_ask;
        if !self.auth.playback || starting {
            return Task::none();
        }
        s.asked = Some(Instant::now());
        s.loading = true;
        let core = self.core.clone();
        Task::perform(async move { core.home().await.map_err(err) }, |r| Message::Browse(Browse::Shelves(r)))
    }

    // --- Saved episodes ------------------------------------------------------

    /// Learns which episodes of a podcast page are in Your Episodes: from
    /// Your Episodes when it is loaded, otherwise by asking about the rows on
    /// screen.
    fn check_saved(&mut self, page: Page) -> Task<Message> {
        if !matches!(page, Page::Show(_)) {
            return Task::none();
        }
        let mut tasks = Vec::new();
        if self.demo && !self.browse.saved_loaded {
            tasks.push(self.load_saved(false));
        }
        let saved = &self.browse.saved;
        let known: HashSet<String> = saved.list.items.iter().zip(&saved.info).filter(|(_, i)| i.saved != Some(false)).map(|(t, _)| t.uri.clone()).collect();
        let complete = self.browse.saved_loaded && !saved.list.loading && saved.list.error.is_none() && (self.demo || saved.list.items.len() < MAX_EPISODES);
        let ask = !self.demo;
        let core = self.core.clone();
        let Some(eps) = self.episodes_mut(page) else { return Task::batch(tasks) };
        for (t, info) in eps.list.items.iter().zip(eps.info.iter_mut()) {
            if info.saved.is_none() && (complete || known.contains(&t.uri)) {
                info.saved = Some(known.contains(&t.uri));
            }
        }
        if ask && !eps.checking {
            let ids: Vec<String> = eps.list.window().filter(|&i| eps.info[i].saved.is_none()).map(|i| web::id_of(&eps.list.items[i].uri).to_string()).collect();
            if !ids.is_empty() {
                eps.checking = true;
                tasks.push(Task::perform(
                    async move {
                        let r = core.web.library_has(Kind::Episode, &ids).await.map_err(err);
                        (ids, r)
                    },
                    move |(ids, r)| Message::Browse(Browse::SavedState(page, ids, r)),
                ));
            }
        }
        Task::batch(tasks)
    }

    /// Saves an episode to Your Episodes (or removes it), wherever it shows.
    pub(super) fn save_episode(&mut self, item: &Item, save: bool) -> Task<Message> {
        let uri = item.uri.clone();
        self.mark_episode(&uri, save);
        if save && self.browse.saved_loaded && self.browse.saved.index_of(&uri).is_none() {
            let mut info = self.browse.shows.values().find_map(|s| s.episodes.index_of(&uri).map(|i| s.episodes.info[i].clone())).unwrap_or_default();
            info.saved = Some(true);
            let eps = &mut self.browse.saved;
            eps.list.items.insert(0, item.clone());
            eps.info.insert(0, info);
            eps.list.selected = eps.list.selected.map(|s| s + 1);
        }
        if self.demo {
            self.toast(saved_message(save));
            return Task::none();
        }
        let core = self.core.clone();
        let id = web::id_of(&uri).to_string();
        Task::perform(async move { core.web.library_set(Kind::Episode, &[id], save).await.map_err(err) }, move |r| {
            Message::Browse(Browse::EpisodeSaved(uri.clone(), save, r))
        })
    }

    fn mark_episode(&mut self, uri: &str, saved: bool) {
        self.browse.saved.mark(uri, saved);
        for s in self.browse.shows.values_mut() {
            s.episodes.mark(uri, saved);
        }
    }

    /// A pasted episode link: its podcast opens and the episode plays.
    pub(super) fn open_episode_link(&mut self, id: String) -> Task<Message> {
        if self.demo {
            self.toast("Episode links open once you sign in.");
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.web.episode(&id).await.map_err(err) }, |r| Message::Browse(Browse::LinkEpisode(r)))
    }

    // --- Following -----------------------------------------------------------

    fn toggle_follow(&mut self, page: Page) -> Task<Message> {
        let (kind, id, now) = match page {
            Page::Artist(_) => match self.browse.artists.get(&page) {
                Some(a) => (Kind::Artist, a.id.clone(), !a.following.unwrap_or(false)),
                None => return Task::none(),
            },
            Page::Show(_) => match self.browse.shows.get(&page) {
                Some(s) => (Kind::Show, s.id.clone(), !s.following.unwrap_or(false)),
                None => return Task::none(),
            },
            _ => return Task::none(),
        };
        self.set_following(page, now);
        if self.demo {
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.web.library_set(kind, &[id], now).await.map_err(err) }, move |r| Message::Browse(Browse::Followed(page, now, r)))
    }

    /// Updates the page, and Your Library when its list is loaded.
    fn set_following(&mut self, page: Page, following: bool) {
        let (tab, entry) = match page {
            Page::Artist(_) => {
                let Some(a) = self.browse.artists.get_mut(&page) else { return };
                a.following = Some(following);
                (2, Entry::from_artist(&json!({ "id": a.id, "name": a.name, "images": images_json(&a.small) })))
            }
            Page::Show(_) => {
                let Some(s) = self.browse.shows.get_mut(&page) else { return };
                s.following = Some(following);
                (3, Entry::from_show(&json!({ "id": s.id, "name": s.name, "publisher": s.publisher, "images": images_json(&s.small) })))
            }
            _ => return,
        };
        let Some(entry) = entry else { return };
        if !self.library.loaded[tab] {
            return;
        }
        self.library.lists[tab].retain(|e| e.id != entry.id);
        if following {
            self.library.lists[tab].insert(0, entry);
        }
        self.library.refresh();
    }

    fn page_name(&self, page: Page) -> String {
        match page {
            Page::Artist(_) => self.browse.artists.get(&page).map(|a| a.name.clone()),
            Page::Show(_) => self.browse.shows.get(&page).map(|s| s.name.clone()),
            _ => None,
        }
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "this".into())
    }

    // --- Playing -------------------------------------------------------------

    /// Plays a row of these pages: episodes start where you left off, and in
    /// demo mode the interface plays along without audio. `None` for other pages.
    pub(super) fn browse_play(&self, page: Page, index: usize) -> Option<Task<Message>> {
        if !matches!(page, Page::Artist(_) | Page::Show(_) | Page::Episodes | Page::Top) {
            return None;
        }
        if self.demo {
            return Some(Task::done(Message::Browse(Browse::DemoPlay(page, index))));
        }
        let e = self.episodes(page)?;
        let at = e.info.get(index).map(EpisodeInfo::start_ms).unwrap_or(0);
        Some(self.play_from(e.list.items.clone(), index, e.list.name.clone(), e.list.uri.clone(), at))
    }

    /// The header play button: plays the page from the top (or pauses it when
    /// it is what is playing); shuffle starts anywhere with shuffle on.
    fn play_page(&mut self, page: Page, shuffle: bool) -> Task<Message> {
        if self.context_is(page) && !shuffle && self.player.item.is_some() {
            return self.update(Message::Transport(Transport::Toggle));
        }
        if shuffle && matches!(page, Page::Artist(_)) && !self.demo {
            return self.gather_shuffle(page);
        }
        let count = self.list(page).map(|l| l.items.len()).unwrap_or(0);
        if count == 0 {
            return Task::none();
        }
        let (first, shuffled) = self.first_song(shuffle);
        Task::batch([shuffled, self.update(Message::PlayRow(page, first % count))])
    }

    /// An artist shuffle: their popular songs and the songs of their newest
    /// albums and singles.
    fn gather_shuffle(&mut self, page: Page) -> Task<Message> {
        let Some(a) = self.browse.artists.get_mut(&page) else { return Task::none() };
        if a.shuffling {
            return Task::none();
        }
        a.shuffling = true;
        let top = a.top.items.clone();
        let id = a.id.clone();
        let mut own: Vec<&Release> = a.releases.iter().filter(|r| matches!(r.group, Group::Album | Group::Single)).collect();
        own.sort_by(|x, y| y.date.cmp(&x.date));
        let albums: Vec<(String, Value)> = own.iter().take(SHUFFLE_RELEASES).map(|r| (r.id.clone(), r.album_json())).collect();
        let core = self.core.clone();
        Task::perform(
            async move {
                let lists = futures::future::join_all(albums.iter().map(|(rid, _)| core.web.album_tracks(rid))).await;
                let mut seen: HashSet<String> = top.iter().map(|t| t.uri.clone()).collect();
                let mut all = top;
                for ((_, album), tracks) in albums.iter().zip(lists) {
                    // A release that doesn't load is left out of the shuffle.
                    let Ok(tracks) = tracks else { continue };
                    all.extend(tracks.iter().filter_map(|t| to_item(t, Some(album))).filter(|t| t.artists.iter().any(|x| x.id == id) && seen.insert(t.uri.clone())));
                }
                Ok(all)
            },
            move |r| Message::Browse(Browse::Pool(page, r)),
        )
    }

    pub(super) fn browse_update(&mut self, msg: Browse) -> Task<Message> {
        match msg {
            // --- Artist pages ----------------------------------------------------
            Browse::ArtistInfo(page, r) => {
                let demo = self.demo;
                let Some(a) = self.browse.artists.get_mut(&page) else { return Task::none() };
                a.loading = false;
                match r {
                    Ok(v) => {
                        a.name = v["name"].as_str().unwrap_or_default().to_string();
                        if let Some(uri) = v["uri"].as_str().filter(|u| !u.is_empty()) {
                            a.uri = uri.to_string();
                        }
                        a.image = img(&v["images"], 640);
                        a.small = img(&v["images"], 300);
                        a.followers = v["followers"]["total"].as_u64().unwrap_or(0);
                        a.genres = v["genres"].as_array().map(|g| g.iter().filter_map(|x| x.as_str()).take(3).map(str::to_string).collect()).unwrap_or_default();
                        a.top.name = Some(a.name.clone());
                        a.top.uri = Some(a.uri.clone());
                        let (id, name) = (a.id.clone(), a.name.clone());
                        let mut tasks = vec![self.artist_covers(page)];
                        if !demo {
                            let core = self.core.clone();
                            tasks.push(Task::perform(async move { core.popular_songs(&id, &name).await.map_err(err) }, move |r| {
                                Message::Browse(Browse::ArtistTop(page, r))
                            }));
                        }
                        return Task::batch(tasks);
                    }
                    Err(e) => {
                        a.error = Some(e);
                        a.top.loading = false;
                    }
                }
            }
            Browse::ArtistTop(page, r) => {
                let Some(a) = self.browse.artists.get_mut(&page) else { return Task::none() };
                a.top.loading = false;
                match r {
                    Ok(list) => a.top.items = list.into_iter().take(10).map(Item::fresh).collect(),
                    Err(e) => a.top.error = Some(e),
                }
                return self.visible_covers(page);
            }
            Browse::ArtistReleases(page, r) => {
                let Some(a) = self.browse.artists.get_mut(&page) else { return Task::none() };
                a.releases_loading = false;
                match r {
                    Ok(list) => {
                        a.releases = list.iter().filter_map(Release::from_json).collect();
                        a.groups = discography(&a.releases);
                        a.latest = latest(&a.releases);
                        a.releases_error = None;
                    }
                    Err(e) => a.releases_error = Some(e),
                }
                return self.artist_covers(page);
            }
            Browse::ShowAll(page, group) => {
                if let Some(a) = self.browse.artists.get_mut(&page) {
                    match a.expanded.iter().position(|g| *g == group) {
                        Some(i) => {
                            a.expanded.remove(i);
                        }
                        None => a.expanded.push(group),
                    }
                }
                return self.artist_covers(page);
            }
            Browse::Pool(page, r) => {
                let Some(a) = self.browse.artists.get_mut(&page) else { return Task::none() };
                a.shuffling = false;
                let (name, uri) = (a.name.clone(), a.uri.clone());
                match r {
                    Ok(items) if !items.is_empty() => {
                        let (first, shuffled) = self.first_song(true);
                        let start = first % items.len();
                        let uris = items.iter().map(|i| i.uri.clone()).collect();
                        let play = match self.remote_play(uris, start, None, 0) {
                            Some(task) => task,
                            None => {
                                let core = self.core.clone();
                                Task::perform(async move { core.play_context(items, start, Some(name), Some(uri), 0).await.map_err(err) }, Message::Done)
                            }
                        };
                        return Task::batch([shuffled, play]);
                    }
                    Ok(_) => self.toast(format!("There's nothing to shuffle for {name} yet.")),
                    Err(e) => self.toast(format!("Couldn't shuffle {name}: {e}")),
                }
            }

            // --- Following -----------------------------------------------------
            Browse::Follow(page) => return self.toggle_follow(page),
            Browse::Following(page, following) => {
                let known = match page {
                    Page::Artist(_) => self.browse.artists.get_mut(&page).map(|a| &mut a.following),
                    Page::Show(_) => self.browse.shows.get_mut(&page).map(|s| &mut s.following),
                    _ => None,
                };
                if let Some(known) = known {
                    // What you clicked meanwhile counts for more than the answer.
                    *known = known.or(following);
                }
            }
            Browse::Followed(page, now, r) => {
                if let Err(e) = r {
                    self.set_following(page, !now);
                    let name = self.page_name(page);
                    self.toast(format!("Couldn't {} {name}: {e}", if now { "follow" } else { "unfollow" }));
                }
            }

            // --- Podcast pages and Your Episodes --------------------------------
            Browse::ShowLoaded(page, r) => {
                let Some(s) = self.browse.shows.get_mut(&page) else { return Task::none() };
                s.loading = false;
                match r {
                    Ok((info, episodes)) => {
                        s.name = info["name"].as_str().unwrap_or_default().to_string();
                        if let Some(uri) = info["uri"].as_str().filter(|u| !u.is_empty()) {
                            s.uri = uri.to_string();
                        }
                        s.publisher = info["publisher"].as_str().unwrap_or_default().to_string();
                        let about = info["description"].as_str().filter(|d| !d.is_empty()).or(info["html_description"].as_str()).unwrap_or_default();
                        s.description = plain(about, 1200);
                        s.image = img(&info["images"], 640);
                        s.small = img(&info["images"], 300);
                        s.total = info["total_episodes"].as_u64().unwrap_or(episodes.len() as u64);
                        let rows = episodes.iter().enumerate().filter_map(|(k, e)| Some((to_item(e, Some(&info))?, EpisodeInfo::from_json(e, k)))).collect();
                        s.episodes.set(rows);
                        s.episodes.list.name = Some(s.name.clone());
                        s.episodes.list.uri = Some(s.uri.clone());
                    }
                    Err(e) => {
                        s.error = Some(e.clone());
                        s.episodes.list.loading = false;
                        s.episodes.list.error = Some(e);
                    }
                }
                return Task::batch([self.show_covers(page), self.check_saved(page)]);
            }
            Browse::About(page) => {
                if let Some(s) = self.browse.shows.get_mut(&page) {
                    s.about = !s.about;
                }
            }
            Browse::Order(page, order) => {
                if let Some(e) = self.episodes_mut(page) {
                    e.reorder(order);
                }
                return Task::batch([self.show_covers(page), self.check_saved(page)]);
            }
            Browse::SaveEpisode(page, index) => {
                let Some(e) = self.episodes(page) else { return Task::none() };
                let Some(item) = e.list.items.get(index).cloned() else { return Task::none() };
                let saved = e.info.get(index).and_then(|i| i.saved).unwrap_or(page == Page::Episodes);
                return self.save_episode(&item, !saved);
            }
            Browse::EpisodeSaved(uri, save, r) => match r {
                Ok(()) => self.toast(saved_message(save)),
                Err(e) => {
                    self.mark_episode(&uri, !save);
                    self.toast(format!("Couldn't {} the episode: {e}", if save { "save" } else { "remove" }));
                }
            },
            Browse::SavedState(page, ids, r) => {
                let Some(eps) = self.episodes_mut(page) else { return Task::none() };
                eps.checking = false;
                let states = r.unwrap_or_else(|e| {
                    // Shown as not saved rather than asked again and again.
                    log::warn!("couldn't check saved episodes: {e}");
                    Vec::new()
                });
                for (k, id) in ids.iter().enumerate() {
                    eps.mark(&format!("spotify:episode:{id}"), states.get(k).copied().unwrap_or(false));
                }
                // Rows that scrolled into view meanwhile.
                return self.check_saved(page);
            }
            Browse::SavedEpisodes(r) => {
                let eps = &mut self.browse.saved;
                let loaded = r.is_ok();
                match r {
                    Ok(list) => {
                        let rows = list
                            .iter()
                            .enumerate()
                            .filter_map(|(k, e)| {
                                let ep = if e["episode"].is_null() { web::entry_track(e) } else { &e["episode"] };
                                let mut info = EpisodeInfo::from_json(ep, k);
                                info.saved = Some(true);
                                Some((to_item(ep, None)?, info))
                            })
                            .collect();
                        eps.set(rows);
                        eps.list.name = Some("Your Episodes".into());
                        eps.list.uri = None;
                    }
                    Err(e) => {
                        eps.list.loading = false;
                        eps.list.error = Some(e);
                        self.browse.saved_loaded = false;
                    }
                }
                let mut tasks = vec![self.show_covers(Page::Episodes)];
                // The podcast on screen learns which of its episodes are saved.
                // Not after a failure: in demo mode that would load again, and fail again.
                if loaded && matches!(self.page, Page::Show(_)) {
                    tasks.push(self.check_saved(self.page));
                }
                return Task::batch(tasks);
            }
            Browse::LinkEpisode(r) => match r {
                Ok(e) => {
                    let Some(item) = to_item(&e, None) else { return Task::none() };
                    let at = EpisodeInfo::from_json(&e, 0).start_ms();
                    let name = e["show"]["name"].as_str().map(str::to_string);
                    let mut tasks = Vec::new();
                    if let Some(show) = e["show"]["id"].as_str().and_then(Sid::new) {
                        tasks.push(self.go(Page::Show(show), true));
                    }
                    tasks.push(self.play_from(vec![item], 0, name, None, at));
                    return Task::batch(tasks);
                }
                Err(e) => self.toast(format!("That episode didn't open: {e}")),
            },

            // --- Your top music ------------------------------------------------
            Browse::Range(range) => {
                self.browse.top.range = range;
                self.browse.top.all_artists = false;
                self.show_top();
                return Task::batch([self.load_top(range), self.top_covers()]);
            }
            Browse::Top(range, r) => {
                let slot = &mut self.browse.top.ranges[range.index()];
                slot.loading = false;
                match r {
                    Ok((songs, artists)) => {
                        slot.songs = songs["items"].as_array().map(|a| a.iter().filter_map(|t| to_item(t, None)).collect()).unwrap_or_default();
                        slot.artists = artists["items"].as_array().map(|a| a.iter().filter_map(Entry::from_artist).collect()).unwrap_or_default();
                        slot.loaded = true;
                        slot.error = None;
                    }
                    Err(e) => slot.error = Some(e),
                }
                if range == self.browse.top.range {
                    self.show_top();
                }
                return self.top_covers();
            }
            Browse::AllArtists => {
                self.browse.top.all_artists = !self.browse.top.all_artists;
                return self.top_covers();
            }

            // --- Every page ----------------------------------------------------
            Browse::Play(page, shuffle) => return self.play_page(page, shuffle),
            Browse::Scrolled(page, v) => {
                if let Some(list) = self.list_mut(page) {
                    list.offset = v.absolute_offset().y;
                    list.height = v.bounds().height;
                }
                let covers = if self.episodes(page).is_some() { self.show_covers(page) } else { Task::none() };
                let check = self.check_saved(page);
                return Task::batch([covers, check, self.update(Message::Scrolled(page, v))]);
            }
            Browse::Measured(page, h) => {
                let Some(slot) = head_slot(page) else { return Task::none() };
                self.browse.heads[slot] = h;
                match self.list_mut(page) {
                    Some(list) if (list.top - h).abs() >= 0.5 => list.top = h,
                    _ => return Task::none(),
                }
                return Task::batch([self.browse_covers(page), self.check_saved(page)]);
            }
            Browse::DemoPlay(page, index) => {
                let Some(list) = self.list(page) else { return Task::none() };
                let Some(item) = list.items.get(index).cloned() else { return Task::none() };
                let upcoming: Vec<Item> = list.items.iter().skip(index + 1).take(50).cloned().collect();
                let (name, uri) = (list.name.clone(), list.uri.clone());
                let at = self.episodes(page).and_then(|e| e.info.get(index)).map(EpisodeInfo::start_ms).unwrap_or(0);
                crate::demo::play(self, item.clone(), at);
                self.queue.current = Some(item);
                self.queue.upcoming = upcoming;
                self.queue.context_name = name;
                self.queue.context_uri = uri;
            }
            Browse::Shelves(result) => {
                let s = &mut self.browse.shelves;
                s.loading = false;
                s.error = None;
                match result {
                    Ok(found) => s.list = Shelves::of(&found),
                    // Those from before stay.
                    Err(e) => s.error = Some(e),
                }
                return self.shelf_covers();
            }
            Browse::AllOf(i) => {
                if let Some(s) = self.browse.shelves.list.get_mut(i) {
                    s.open = !s.open;
                }
                return self.shelf_covers();
            }
            Browse::Retry(page) => {
                match page {
                    Page::Home => {
                        self.browse.shelves.asked = None;
                        return self.load_shelves();
                    }
                    Page::Artist(_) => {
                        self.browse.artists.remove(&page);
                    }
                    Page::Show(_) => {
                        self.browse.shows.remove(&page);
                    }
                    Page::Episodes => self.browse.saved_loaded = false,
                    Page::Top => {
                        let r = self.browse.top.range.index();
                        self.browse.top.ranges[r] = TopRange::default();
                    }
                    _ => return self.update(Message::Lib(Lib::Refresh(page))),
                }
                return self.load_browse(page);
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(id: &str, name: &str, group: &str, kind: &str, date: &str, tracks: u32) -> Release {
        Release::from_json(&json!({ "id": id, "name": name, "album_group": group, "album_type": kind, "release_date": date, "total_tracks": tracks })).unwrap()
    }

    fn episode(uri: &str, date: &str, pos: usize) -> (Item, EpisodeInfo) {
        (Item { uri: uri.into(), ..Item::default() }, EpisodeInfo { pos, date: date.into(), ..EpisodeInfo::default() })
    }

    #[test]
    fn follower_counts_read_naturally() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1_000), "1,000");
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(followers(1_234_567), "1,234,567 followers");
        assert_eq!(followers(1), "1 follower");
        assert_eq!(songs(1), "1 song");
        assert_eq!(episode_count(1_240), "1,240 episodes");
    }

    #[test]
    fn dates_are_as_precise_as_spotify_knows() {
        assert_eq!(release_date("2026-11-20"), "20 Nov 2026");
        assert_eq!(release_date("2026-03-01"), "1 Mar 2026");
        assert_eq!(release_date("2019-04"), "Apr 2019");
        assert_eq!(release_date("2019"), "2019");
        assert_eq!(release_date(""), "");
        assert_eq!(episode_date("2026-12-14", 2026), "14 Dec");
        assert_eq!(episode_date("2025-12-14", 2026), "14 Dec 2025");
        assert_eq!(episode_date("2026", 2026), "2026");
        assert_eq!(episode_date("2026-05", 2026), "May 2026");
    }

    #[test]
    fn resume_progress_and_time_left() {
        let mut e = EpisodeInfo { resume_ms: 15 * 60_000, ..EpisodeInfo::default() };
        assert_eq!(e.progress(60 * 60_000), Some(0.25));
        assert_eq!(e.start_ms(), 15 * 60_000);
        assert_eq!(time_left(60 * 60_000, e.resume_ms), "45 min left");
        assert_eq!(time_left(90 * 60_000, 25 * 60_000), "1 h 5 min left");
        assert_eq!(time_left(125 * 60_000, 5 * 60_000), "2 h left");
        assert_eq!(time_left(60_000, 50_000), "1 min left");
        e.played = true;
        assert_eq!(e.progress(60 * 60_000), None, "finished episodes show as played, not as progress");
        assert_eq!(e.start_ms(), 0, "finished episodes start over");
        assert_eq!(EpisodeInfo::default().progress(1000), None, "untouched episodes have no bar");
        let from = EpisodeInfo::from_json(&json!({ "release_date": "2026-12-14", "description": "<p>Hello &amp;\n\n world</p>", "resume_point": { "fully_played": false, "resume_position_ms": 1200 } }), 3);
        assert_eq!((from.date.as_str(), from.description.as_str(), from.resume_ms, from.played), ("2026-12-14", "Hello & world", 1200, false));
    }

    #[test]
    fn episodes_sort_both_ways_keeping_ties_in_order() {
        let rows = vec![episode("b", "2026-12-07", 0), episode("a", "2026-12-14", 1), episode("c2", "2026-11-30", 2), episode("c1", "2026-11-30", 3)];
        let uris = |rows: &[(Item, EpisodeInfo)]| rows.iter().map(|r| r.0.uri.as_str()).collect::<Vec<_>>().join(" ");
        let newest = sort_episodes(rows, Order::Newest);
        assert_eq!(uris(&newest), "a b c2 c1");
        let oldest = sort_episodes(newest, Order::Oldest);
        assert_eq!(uris(&oldest), "c1 c2 b a");
        assert_eq!(uris(&sort_episodes(oldest, Order::Newest)), "a b c2 c1", "sorting back gives the same order");
    }

    #[test]
    fn episode_lists_reorder_and_count_saved() {
        let mut e = Episodes::new(600.0, 0.0, Some(Order::Newest));
        e.set(vec![episode("old", "2026-01-01", 0), episode("new", "2026-06-01", 1)]);
        assert_eq!(e.list.items[0].uri, "new");
        assert_eq!(e.list.row(), EPISODE_ROW);
        e.reorder(Order::Oldest);
        assert_eq!((e.list.items[0].uri.as_str(), e.info[0].date.as_str()), ("old", "2026-01-01"), "details move with their rows");
        e.mark("new", true);
        e.mark("old", false);
        assert_eq!(e.saved_count(), 1);
        let mut saved = Episodes::new(600.0, 0.0, None);
        saved.set(vec![episode("old", "2026-01-01", 0), episode("new", "2026-06-01", 1)]);
        assert_eq!(saved.list.items[0].uri, "old", "Your Episodes keeps the order you saved them in");
    }

    #[test]
    fn discography_groups_newest_first_without_duplicates() {
        let list = vec![
            release("a1", "First", "album", "album", "2019-04-12", 10),
            release("s1", "Hit", "single", "single", "2026-11-20", 1),
            release("a2", "Second", "album", "album", "2024-10-07", 12),
            release("e1", "Four Songs", "single", "single", "2025-06-03", 4),
            release("a2b", "second", "album", "album", "2023-01-01", 12),
            release("v1", "Night Drive", "appears_on", "compilation", "2026-12-01", 20),
            release("c1", "Early Recordings", "", "compilation", "2025-08-29", 14),
        ];
        let groups = discography(&list);
        let ids = |g: &[usize]| g.iter().map(|&i| list[i].id.as_str()).collect::<Vec<_>>();
        assert_eq!(groups.iter().map(|g| g.0).collect::<Vec<_>>(), Group::ALL.to_vec());
        assert_eq!(ids(&groups[0].1), ["a2", "a1"], "newest first; the older copy of a re-issue is dropped");
        assert_eq!(ids(&groups[1].1), ["s1", "e1"]);
        assert_eq!(ids(&groups[2].1), ["c1"], "album_type stands in for a missing album_group");
        assert_eq!(ids(&groups[3].1), ["v1"]);
        assert_eq!(latest(&list).map(|i| list[i].id.as_str()), Some("s1"), "appearances aren't the artist's latest release");
        assert_eq!((list[1].label, list[3].label, list[6].label), ("Single", "EP", "Compilation"));
        assert_eq!(list[3].sub(), "2025 · EP");
        let only_singles = vec![release("s1", "Hit", "single", "single", "2026-11-20", 1)];
        assert_eq!(discography(&only_singles).len(), 1, "empty sections are left out");
        assert_eq!(discography(&[]).len(), 0);
    }

    #[test]
    fn rows_below_a_header_are_virtualised_from_where_they_start() {
        let items = vec![Item::default(); 200];
        let list = TrackList { items, offset: 0.0, height: 600.0, top: 400.0, row_height: EPISODE_ROW, ..TrackList::default() };
        assert_eq!(list.window().start, 0);
        let scrolled = TrackList { offset: 400.0 + 50.0 * EPISODE_ROW, ..list };
        let w = scrolled.window();
        assert!(w.start <= 50 && w.start >= 44 && w.end > 54 && w.len() < 30, "{w:?}");
    }

    #[test]
    fn ranges_match_the_api() {
        assert_eq!(Range::ALL.map(Range::api), ["short_term", "medium_term", "long_term"]);
        assert_eq!(Range::ALL.map(Range::label), ["Last 4 weeks", "Last 6 months", "Last year"]);
    }

    #[test]
    fn demo_catalogue_fills_every_section() {
        let (info, top, releases) = crate::demo::artist("artist0");
        assert_eq!(info["name"], "Lumen Avenue");
        assert!(info["followers"]["total"].as_u64().unwrap() > 1000);
        assert_eq!(top.len(), 10);
        let releases: Vec<Release> = releases.iter().filter_map(Release::from_json).collect();
        let groups = discography(&releases);
        assert_eq!(groups.len(), 4, "albums, singles and EPs, a compilation and an appearance");
        let newest = &releases[latest(&releases).unwrap()];
        assert_eq!((newest.date.as_str(), newest.label), ("2026-11-20", "Single"));
        // Every release opens as an album page with its songs.
        for r in &releases {
            let (album, songs) = crate::demo::collection(crate::app::library::EntryKind::Album, &r.id);
            assert_eq!(album["name"], r.name.as_str());
            assert!(!songs.is_empty(), "{} has songs", r.name);
        }
        let (show, episodes) = crate::demo::show("demoshow0");
        assert_eq!(show["total_episodes"].as_u64(), Some(episodes.len() as u64));
        assert!(episodes.windows(2).all(|w| w[0]["release_date"].as_str() >= w[1]["release_date"].as_str()), "newest first");
        let saved = crate::demo::saved_episodes();
        assert!(saved.len() > 10 && saved.iter().all(|e| e["episode"]["show"]["id"].is_string()));
        let (songs, artists) = crate::demo::top("short_term");
        assert_eq!(songs["items"].as_array().map(Vec::len), Some(50));
        let uris: HashSet<&str> = songs["items"].as_array().unwrap().iter().filter_map(|t| t["uri"].as_str()).collect();
        assert_eq!(uris.len(), 50, "no song twice");
        assert_eq!(artists["items"].as_array().map(Vec::len), Some(8));
        assert_ne!(crate::demo::top("long_term").0, songs, "each range has its own order");
    }
}
