//! Your Library, Search, playlist and album pages, the playlist editor, the
//! row menu and the drag ghost.
use super::{icon, icon_button, icon_filled, time, tip_for, tracklist, BOLD, SEMIBOLD};
use crate::app::library::{Collection, Entry, EntryKind, Lib, LibSort, LibTab, MenuAction, Payload, SearchTab, Target, TrackSort, ENTRY_HEIGHT};
use crate::app::{App, Message, Page, Sid};
use crate::ui::grab::grab;
use crate::ui::icons::Icon;
use crate::ui::theme;
use iced::widget::{button, column, container, image, mouse_area, pick_list, row, scrollable, text, text_input, Space};
use iced::{gradient, Alignment, Background, Border, Color, Element, Length, Padding, Point, Radians};

pub(super) const PAGE: Padding = Padding { top: 20.0, right: 24.0, bottom: 12.0, left: 24.0 };
pub(super) const CARD: f32 = 148.0;

fn m(l: Lib) -> Message {
    Message::Lib(l)
}

// --- Shared pieces -----------------------------------------------------------

/// A cover from the cache, or a quiet placeholder with an icon.
pub(super) fn cover<'a>(app: &'a App, url: Option<String>, size: f32, round: bool, placeholder: Icon) -> Element<'a, Message> {
    let radius = if round { size / 2.0 } else if size > 100.0 { 8.0 } else { 4.0 };
    match url.and_then(|u| app.covers.get(&u).cloned()) {
        Some(h) => image(h).width(size).height(size).border_radius(radius).into(),
        None => container(icon(placeholder, (size * 0.38).clamp(14.0, 48.0), theme::FAINT))
            .center(size)
            .style(move |_| container::Style { background: Some(Background::Color(theme::well())), border: Border { radius: radius.into(), ..Border::default() }, ..Default::default() })
            .into(),
    }
}

fn placeholder_icon(kind: EntryKind) -> Icon {
    match kind {
        EntryKind::Playlist => Icon::ListMusic,
        EntryKind::Album => Icon::Disc3,
        EntryKind::Artist => Icon::User,
        EntryKind::Show => Icon::Podcast,
    }
}

/// The Liked Songs art: Spotify's violet gradient with a heart.
pub fn liked_art<'a>(size: f32) -> Element<'a, Message> {
    let radius = if size > 100.0 {
        theme::RADIUS_SM
    } else if size >= 48.0 {
        6.0
    } else {
        4.0
    };
    container(icon_filled(Icon::Heart, (size * 0.36).round(), Color::WHITE))
        .center(size)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(
                gradient::Linear::new(Radians(2.4)).add_stop(0.0, Color::from_rgb8(0x4f, 0x2d, 0xf5)).add_stop(1.0, Color::from_rgb8(0xc6, 0xb8, 0xf7)).into(),
            )),
            border: Border { radius: radius.into(), ..Border::default() },
            ..container::Style::default()
        })
        .into()
}

pub(super) fn chips<'a, T: Copy + PartialEq + 'a>(all: &'a [T], selected: T, label: fn(T) -> &'static str, on: fn(T) -> Message) -> Element<'a, Message> {
    row(all.iter().map(|&t| {
        button(text(label(t)).size(theme::T_BODY).font(if t == selected { SEMIBOLD } else { iced::Font::DEFAULT }))
            .padding([5.0, theme::S3 + 2.0])
            .style(theme::chip(t == selected))
            .on_press(on(t))
            .into()
    }))
    .spacing(theme::S2)
    .into()
}

pub(super) fn title<'a>(t: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(t).size(theme::T_TITLE).font(BOLD).into()
}

pub(super) fn section_title<'a>(t: &'a str) -> Element<'a, Message> {
    text(t).size(theme::T_HEADING + 2.0).font(BOLD).into()
}

fn empty<'a>(i: Icon, heading: &'a str, body: String) -> Element<'a, Message> {
    container(
        column![icon(i, 36.0, theme::FAINT), text(heading).size(theme::T_HEADING).font(SEMIBOLD), text(body).size(theme::T_BODY).color(theme::DIM).align_x(Alignment::Center)]
            .spacing(theme::S2)
            .align_x(Alignment::Center)
            .max_width(380),
    )
    .center_x(Length::Fill)
    .padding([48.0, 0.0])
    .into()
}

/// A Library or search row: cover, name, second line. Click opens, drag
/// onto a playlist adds its songs.
fn entry_row<'a>(app: &'a App, e: &'a Entry, active: bool) -> Element<'a, Message> {
    let round = e.kind == EntryKind::Artist;
    let content = row![
        cover(app, e.thumb(), 40.0, round, placeholder_icon(e.kind)),
        column![
            text(e.name.as_str()).size(theme::T_LABEL).color(if active { theme::accent() } else { theme::TEXT }).font(SEMIBOLD).wrapping(text::Wrapping::None),
            text(e.sub.as_str()).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None)
        ]
        .spacing(1)
        .width(Length::Fill)
        .clip(true),
    ]
    .spacing(theme::S3)
    .align_y(Alignment::Center);
    let open = match e.page() {
        Some(p) => Message::Lib(Lib::Open(p)),
        None => Message::NotYet(if round { "Artist pages" } else { "Podcast pages" }),
    };
    let b = button(container(content).height(ENTRY_HEIGHT).align_y(Alignment::Center)).width(Length::Fill).padding([0.0, theme::S2]).style(theme::row_button(active)).on_press(open);
    let mut g = grab(b);
    if let Some(payload) = e.payload() {
        g = g.on_drag(move |p| m(Lib::DragBegin(payload.clone(), p)));
    }
    g.into()
}

/// A card for search and "jump back in": cover, name, second line.
fn card<'a>(app: &'a App, e: &'a Entry) -> Element<'a, Message> {
    let round = e.kind == EntryKind::Artist;
    let body = column![
        cover(app, e.thumb(), CARD - 16.0, round, placeholder_icon(e.kind)),
        text(e.name.as_str()).size(theme::T_LABEL).font(SEMIBOLD).wrapping(text::Wrapping::None),
        text(e.sub.as_str()).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None),
    ]
    .spacing(theme::S1 + 2.0)
    .width(CARD - 16.0)
    .clip(true);
    let open = match e.page() {
        Some(p) => Message::Lib(Lib::Open(p)),
        None => Message::NotYet(if round { "Artist pages" } else { "Podcast pages" }),
    };
    let b = button(body).padding(theme::S2).width(CARD).style(theme::row_button(false)).on_press(open);
    let mut area = mouse_area(b);
    if matches!(e.kind, EntryKind::Album | EntryKind::Playlist) {
        area = area.on_double_click(m(Lib::PlayCollection(e.kind, e.id.clone())));
    }
    let mut g = grab(area);
    if let Some(payload) = e.payload() {
        g = g.on_drag(move |p| m(Lib::DragBegin(payload.clone(), p)));
    }
    g.into()
}

/// A row of cards that clips at the panel edge (no wrapping, no scrolling).
fn shelf<'a>(app: &'a App, heading: &'a str, entries: &'a [Entry]) -> Option<Element<'a, Message>> {
    if entries.is_empty() {
        return None;
    }
    Some(column![section_title(heading), row(entries.iter().take(8).map(|e| card(app, e))).spacing(theme::S1)].spacing(theme::S2).into())
}

/// A virtualised list of entry rows.
fn entry_list<'a>(app: &'a App, entries: Vec<&'a Entry>, rows: crate::app::library::Rows, lead: Option<Element<'a, Message>>, page: Page, on_scroll: fn(iced::widget::scrollable::Viewport) -> Lib) -> Element<'a, Message> {
    let lead_h = if lead.is_some() { ENTRY_HEIGHT } else { 0.0 };
    let shifted = crate::app::library::Rows { offset: (rows.offset - lead_h).max(0.0), height: rows.height };
    let w = shifted.window(entries.len(), ENTRY_HEIGHT);
    let mut col: Vec<Element<'a, Message>> = Vec::with_capacity(w.len() + 3);
    if let Some(l) = lead {
        col.push(l);
    }
    col.push(Space::new().height(w.start as f32 * ENTRY_HEIGHT).into());
    let current = app.page;
    for e in &entries[w.clone()] {
        let active = e.page() == Some(current);
        col.push(entry_row(app, e, active));
    }
    col.push(Space::new().height((entries.len() - w.end) as f32 * ENTRY_HEIGHT).into());
    // Thumbnails line up with the page title; the hover fill reaches 8 px past.
    let list = scrollable(column(col).padding([0.0, theme::S4]))
        .id(page.scroll_id())
        .on_scroll(move |v| m(on_scroll(v)))
        .style(theme::scroll)
        .height(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

// --- Your Library -----------------------------------------------------------------

/// The tabs, filter and sort of Your Library fit on one line from this width.
const LIBRARY_BAR_ONE_LINE: f32 = 740.0;

pub fn library(app: &App) -> Element<'_, Message> {
    let lib = &app.library;
    let new = button(row![icon(Icon::Plus, theme::ICON_ROW, theme::TEXT), text("New playlist").size(theme::T_BODY).font(SEMIBOLD)].spacing(theme::S2).align_y(Alignment::Center))
        .padding([6.0, theme::S3 + 2.0])
        .style(theme::ghost)
        .on_press(m(Lib::NewPlaylist));
    let head = row![title("Your Library"), Space::new().width(Length::Fill), new].align_y(Alignment::Center);
    // Tabs, then the filter and sort: on one line when they fit, else on two.
    let bar = iced::widget::responsive(move |size| {
        let wide = size.width >= LIBRARY_BAR_ONE_LINE;
        let filter = text_input("Filter", &lib.filter)
            .on_input(|s| m(Lib::Filter(s)))
            .padding([6.0, theme::S3])
            .size(theme::T_BODY)
            .width(if wide { Length::Fixed(180.0) } else { Length::Fill })
            .style(theme::input);
        let sort = super::pages::segmented("seg-lib-sort", LibSort::ALL.iter().map(|s| (s.label(), m(Lib::Sort(*s)))).collect(), LibSort::ALL.iter().position(|s| *s == lib.sort).unwrap_or(0));
        let tabs = chips(&LibTab::ALL, lib.tab, LibTab::label, |t| m(Lib::Tab(t)));
        if wide {
            row![tabs, Space::new().width(Length::Fill), filter, sort].spacing(theme::S2).align_y(Alignment::Center).into()
        } else {
            column![tabs, row![filter, sort].spacing(theme::S2).align_y(Alignment::Center)].spacing(theme::S2).into()
        }
    })
    .height(Length::Shrink);

    let list = lib.current();
    let entries: Vec<&Entry> = lib.shown.iter().map(|&i| &list[i]).collect();
    let body: Element<'_, Message> = if lib.loading && entries.is_empty() {
        tracklist::skeleton()
    } else if entries.is_empty() && !lib.filter.is_empty() {
        empty(Icon::Search, "Nothing matches", format!("Nothing in your {} matches “{}”.", lib.tab.label().to_lowercase(), lib.filter))
    } else if entries.is_empty() && !matches!(lib.tab, LibTab::Playlists | LibTab::Podcasts) {
        empty(Icon::LibraryBig, "Nothing here yet", format!("{} you save on Spotify show up here.", lib.tab.label()))
    } else {
        let lead = match lib.tab {
            _ if !lib.filter.is_empty() => None,
            LibTab::Playlists => Some(liked_row(app)),
            LibTab::Podcasts => Some(super::browse::episodes_row(app)),
            _ => None,
        };
        entry_list(app, entries, lib.rows, lead, Page::Library, Lib::Scrolled)
    };
    column![container(column![head, bar].spacing(theme::S3)).padding(PAGE), body].into()
}

fn liked_row(app: &App) -> Element<'_, Message> {
    let count = app.liked_count();
    let sub = if count == 1 { "Playlist · 1 song".to_string() } else { format!("Playlist · {count} songs") };
    let content = row![
        liked_art(40.0),
        column![
            text("Liked Songs").size(theme::T_LABEL).font(SEMIBOLD),
            row![icon_filled(Icon::Pin, 11.0, theme::accent()), text(sub).size(theme::T_SMALL).color(theme::DIM)].spacing(theme::S1).align_y(Alignment::Center)
        ]
        .spacing(1)
    ]
    .spacing(theme::S3)
    .align_y(Alignment::Center);
    let b = button(container(content).height(ENTRY_HEIGHT).align_y(Alignment::Center)).width(Length::Fill).padding([0.0, theme::S2]).style(theme::row_button(false)).on_press(Message::Go(Page::Liked));
    // Songs dropped here are saved, as on Liked Songs in the sidebar.
    drop_zone(app, b, Target::Liked)
}

/// A place to drop songs: outlined while something is dragged over it.
fn drop_zone<'a>(app: &App, content: impl Into<Element<'a, Message>>, target: Target) -> Element<'a, Message> {
    let over = app.drag.as_ref().is_some_and(|d| d.target.as_ref() == Some(&target));
    let body = container(content).style(move |_| container::Style {
        border: Border { color: if over { theme::accent() } else { Color::TRANSPARENT }, width: if over { 1.5 } else { 0.0 }, radius: theme::RADIUS_SM.into() },
        background: over.then(|| Background::Color(theme::with_alpha(theme::accent(), 0.12))),
        ..Default::default()
    });
    mouse_area(body).on_enter(m(Lib::DropEnter(target.clone()))).on_exit(m(Lib::DropLeave(target))).into()
}

// --- Search -------------------------------------------------------------------------

pub fn search(app: &App) -> Element<'_, Message> {
    let s = &app.search;
    // The search field lives in the title bar, as in Spotify.
    let title = if app.query_is_empty() { "Search" } else { "Results" };
    let mut head = column![text(title).size(theme::T_TITLE).font(SEMIBOLD)].spacing(theme::S3);
    if !app.query_is_empty() {
        head = head.push(chips(&SearchTab::ALL, s.tab, SearchTab::label, |t| m(Lib::SearchTab(t))));
    }
    let head = container(head).padding(PAGE);

    if app.query_is_empty() {
        let home = scrollable(container(search_home(app)).padding(Padding { top: 0.0, ..PAGE })).style(theme::scroll).height(Length::Fill);
        return column![head, crate::ui::bounce::bounce(home, app.motion_on())].into();
    }
    if let Some(e) = &s.error {
        return column![head, empty(Icon::Search, "Search didn't work", e.clone())].into();
    }
    let nothing = s.songs.items.is_empty() && s.artists.is_empty() && s.albums.is_empty() && s.playlists.is_empty() && s.shows.is_empty();
    if s.shown_query.is_empty() || (s.loading && nothing) {
        return column![head, tracklist::skeleton()].into();
    }
    let body: Element<'_, Message> = match s.tab {
        SearchTab::All if nothing => empty(Icon::Search, "No results", format!("Nothing for “{}”. Check the spelling, or try fewer words.", s.shown_query)),
        SearchTab::All => crate::ui::bounce::bounce(
            scrollable(container(search_all(app)).padding(Padding { top: 0.0, ..PAGE })).id(Page::Search.scroll_id()).style(theme::scroll).height(Length::Fill),
            app.motion_on(),
        )
        .into(),
        SearchTab::Songs => tracklist::list(app, Page::Search, &s.songs),
        tab => {
            let list = s.entries(tab);
            if list.is_empty() {
                empty(Icon::Search, "No results", format!("No {} for “{}”.", tab.label().to_lowercase(), s.shown_query))
            } else {
                entry_list(app, list.iter().collect(), s.rows, None, Page::Search, Lib::SearchScrolled)
            }
        }
    };
    column![head, body].into()
}

fn search_home(app: &App) -> Element<'_, Message> {
    let mut col = column![].spacing(theme::S5);
    if app.prefs.recent_searches.is_empty() {
        col = col.push(
            column![
                section_title("Search"),
                text("Type above, or paste a Spotify link to a song, album, playlist, artist or podcast. Press Ctrl K any time to come back here.").size(theme::T_BODY).color(theme::DIM)
            ]
            .spacing(theme::S2),
        );
    } else {
        let recent = row(app.prefs.recent_searches.iter().map(|q| {
            let main = button(row![icon(Icon::Clock, 14.0, theme::DIM), text(q.as_str()).size(theme::T_BODY)].spacing(theme::S2).align_y(Alignment::Center))
                .padding(Padding { top: 6.0, right: 4.0, bottom: 6.0, left: theme::S3 })
                .style(|_, _| button::Style { text_color: theme::TEXT, ..Default::default() })
                .on_press(m(Lib::Recent(q.clone())));
            let x = button(icon(Icon::X, 12.0, theme::FAINT)).padding([6.0, theme::S2]).style(|_, _| button::Style::default()).on_press(m(Lib::ForgetRecent(Some(q.clone()))));
            container(row![main, x].align_y(Alignment::Center)).style(|_| container::Style { background: Some(Background::Color(theme::well())), border: Border { radius: 999.0.into(), ..Border::default() }, ..Default::default() }).into()
        }))
        .spacing(theme::S2)
        .wrap();
        let clear = button(text("Clear").size(theme::T_SMALL).color(theme::DIM)).padding(0).style(|_, _| button::Style::default()).on_press(m(Lib::ForgetRecent(None)));
        col = col.push(column![row![section_title("Recent searches"), Space::new().width(Length::Fill), clear].align_y(Alignment::Center), recent].spacing(theme::S3));
    }
    let playlists = app.library.playlists();
    if !playlists.is_empty() {
        col = col.push(column![section_title("Your playlists"), row(playlists.iter().take(12).map(|e| card(app, e))).spacing(theme::S1).wrap()].spacing(theme::S2));
    }
    col.into()
}

fn search_all(app: &App) -> Element<'_, Message> {
    let s = &app.search;
    let q = s.shown_query.to_lowercase();
    // Top result: the artist when the name matches (or sings the first song),
    // then an album with that exact name, then the first song.
    let first_song_artist = s.songs.items.first().and_then(|t| t.artists.first()).map(|a| a.id.as_str());
    let best: Option<Element<'_, Message>> = if let Some(a) = s.artists.first().filter(|a| a.name.to_lowercase() == q || Some(a.id.as_str()) == first_song_artist) {
        Some(top_result(app, a.thumb(), true, a.name.clone(), "Artist".into(), a.page().map(|p| m(Lib::Open(p))).unwrap_or(Message::NotYet("Artist pages")), None, None))
    } else if let Some(al) = s.albums.first().filter(|a| a.name.to_lowercase() == q) {
        Some(top_result(app, al.thumb(), false, al.name.clone(), al.sub.clone(), al.page().map(|p| m(Lib::Open(p))).unwrap_or(Message::Back), Some(m(Lib::PlayCollection(EntryKind::Album, al.id.clone()))), al.payload()))
    } else if let Some(t) = s.songs.items.first() {
        let open = t.album.as_ref().and_then(|a| Sid::new(&a.id)).map(|id| m(Lib::Open(Page::Album(id)))).unwrap_or(Message::PlayRow(Page::Search, 0));
        let artists = t.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
        let payload = Payload::Tracks { uris: vec![t.uri.clone()], label: t.name.clone(), from: None };
        Some(top_result(app, t.image.as_deref().map(|u| spotidwid_core::web::thumb(u, 64)), false, t.name.clone(), format!("Song · {artists}"), open, Some(Message::PlayRow(Page::Search, 0)), Some(payload)))
    } else {
        s.artists.first().map(|a| top_result(app, a.thumb(), true, a.name.clone(), "Artist".into(), a.page().map(|p| m(Lib::Open(p))).unwrap_or(Message::NotYet("Artist pages")), None, None))
    };
    let mut top = row![].spacing(theme::S5);
    if let Some(b) = best {
        top = top.push(column![section_title("Top result"), b].spacing(theme::S2).width(340));
    }
    if !s.songs.items.is_empty() {
        let songs = column((0..s.songs.items.len().min(4)).map(|i| tracklist::row(app, Page::Search, i, &s.songs.items[i], false)));
        top = top.push(column![section_title("Songs"), songs].spacing(theme::S2).width(Length::Fill));
    }
    let mut col = column![top].spacing(theme::S5);
    for (heading, list) in [("Artists", &s.artists), ("Albums", &s.albums), ("Playlists", &s.playlists), ("Podcasts", &s.shows)] {
        if let Some(sh) = shelf(app, heading, list) {
            col = col.push(sh);
        }
    }
    col.into()
}

#[allow(clippy::too_many_arguments)]
fn top_result<'a>(app: &'a App, image: Option<String>, round: bool, name: String, sub: String, open: Message, play: Option<Message>, payload: Option<Payload>) -> Element<'a, Message> {
    let body = column![cover(app, image, 92.0, round, if round { Icon::User } else { Icon::Music }), text(name).size(theme::T_TITLE).font(BOLD).wrapping(text::Wrapping::None), text(sub).size(theme::T_BODY).color(theme::DIM).wrapping(text::Wrapping::None)]
        .spacing(theme::S2)
        .clip(true);
    let b = button(container(body).padding(theme::S4).width(Length::Fill)).padding(0).width(Length::Fill).style(|_, st| button::Style {
        background: Some(Background::Color(if matches!(st, button::Status::Hovered) { theme::active() } else { theme::well() })),
        border: Border { radius: theme::RADIUS_SM.into(), width: if theme::clean() { 1.0 } else { 0.0 }, color: theme::border() },
        text_color: theme::TEXT,
        ..Default::default()
    });
    let mut area = mouse_area(b.on_press(open));
    if let Some(p) = play {
        area = area.on_double_click(p);
    }
    let mut g = grab(area);
    if let Some(payload) = payload {
        g = g.on_drag(move |p| m(Lib::DragBegin(payload.clone(), p)));
    }
    g.into()
}

// --- Playlist and album pages ----------------------------------------------

pub fn collection(app: &App, page: Page) -> Element<'_, Message> {
    let Some(c) = app.collection(page) else { return tracklist::skeleton() };
    if c.loading {
        return column![container(Space::new().height(152)).padding(PAGE), tracklist::skeleton()].into();
    }
    if let Some(e) = &c.error {
        return empty(Icon::ListMusic, "This didn't load", e.clone());
    }
    let me = app.me();
    let art: Element<'_, Message> = if c.liked { liked_art(152.0) } else { cover(app, c.image.clone(), 152.0, false, placeholder_icon(c.kind)) };
    let art: Element<'_, Message> = if c.owned(me) { tip_for(mouse_area(art).on_press(m(Lib::Edit(page))).interaction(iced::mouse::Interaction::Pointer), "Edit details") } else { art };
    let eyebrow = c.eyebrow();
    let count = c.all.len();
    let songs = if count == 1 { "1 song".to_string() } else { format!("{count} songs") };
    let mut meta: Vec<String> = Some(c.owner.clone()).filter(|o| !o.is_empty()).into_iter().collect();
    if !c.year.is_empty() {
        meta.push(c.year.clone());
    }
    if c.followers > 0 {
        meta.push(format!("{} saves", c.followers));
    }
    meta.push(format!("{songs}, {}", crate::app::library::long_duration(c.duration_ms())));
    let mut info = column![text(eyebrow).size(theme::T_CAPTION).color(theme::FAINT).font(SEMIBOLD), title(c.name.as_str())].spacing(theme::S1);
    if !c.description.is_empty() {
        info = info.push(text(c.description.as_str()).size(theme::T_BODY).color(theme::DIM).wrapping(text::Wrapping::WordOrGlyph));
    }
    info = info.push(text(meta.join(" · ")).size(theme::T_SMALL).color(theme::DIM));
    let header = row![art, info.width(Length::Fill)].spacing(theme::S5).align_y(Alignment::End);

    let playing_this = app.player.playing && !c.uri.is_empty() && app.queue.context_uri.as_deref() == Some(c.uri.as_str());
    let play = button(container(icon_filled(if playing_this { Icon::Pause } else { Icon::Play }, 20.0, theme::on(theme::accent()))).center(44))
        .padding(0)
        .style(move |_, st| {
            let mut s = theme::pill(theme::accent())(&iced::Theme::Dark, st);
            s.border.radius = 22.0.into();
            s
        })
        .on_press_maybe((count > 0).then(|| m(Lib::PlayAll(page, false))));
    let mut actions = row![tip_for(play, if playing_this { "Pause" } else { "Play" }), icon_button(Icon::Shuffle, "Shuffle play", m(Lib::PlayAll(page, true)), false)].spacing(theme::S2).align_y(Alignment::Center);
    if !c.owned(me) && !c.liked {
        let (i, tip) = if c.saved { (Icon::CircleCheck, "Remove from Your Library") } else { (Icon::Plus, "Save to Your Library") };
        actions = actions.push(icon_button(i, tip, m(Lib::ToggleSave(page)), c.saved));
    }
    if c.owned(me) {
        actions = actions.push(icon_button(Icon::Pencil, "Edit details", m(Lib::Edit(page)), false));
    }
    if c.editable(me) {
        actions = actions.push(icon_button(Icon::ListPlus, "Add songs", m(Lib::FinderToggle(page)), c.finder.is_some()));
    }
    if !c.liked {
        // Liked Songs is private to you: it has no link.
        actions = actions.push(icon_button(Icon::Link, "Copy link", m(Lib::CopyLink(spotidwid_core::web::open_url_of(&c.uri))), false));
    }
    actions = actions.push(Space::new().width(Length::Fill));
    let find = match (c.kind, c.liked) {
        (_, true) => "Find in Liked Songs",
        (EntryKind::Album, _) => "Find in album",
        _ => "Find in playlist",
    };
    actions = actions.push(text_input(find, &c.filter).on_input(move |s| m(Lib::CollFilter(page, s))).padding([6.0, theme::S3]).size(theme::T_BODY).width(180).style(theme::input));
    if c.kind == EntryKind::Playlist {
        let sorts: &'static [TrackSort] = if c.liked { &TrackSort::LIKED } else { &TrackSort::ALL };
        actions = actions.push(
            pick_list(sorts, Some(c.sort), move |s| m(Lib::CollSort(page, s)))
                .text_size(theme::T_BODY)
                .padding([6.0, theme::S3])
                .style(theme::pick)
                .menu_style(theme::pick_menu),
        );
    }

    let mut top = column![header, actions].spacing(theme::S4);
    if let Some(f) = &c.finder {
        top = top.push(finder(app, page, f));
    }
    let list: Element<'_, Message> = if c.all.is_empty() {
        empty(
            Icon::ListMusic,
            "Nothing here yet",
            if c.liked {
                "Songs you like show up here. Press + beside any song, or drag songs onto Liked Songs in the sidebar.".into()
            } else if c.editable(me) {
                "Find songs with the add button above, press + beside any song and pick this playlist, or drag songs onto it in the sidebar.".into()
            } else {
                "This playlist is empty.".into()
            },
        )
    } else if c.list.items.is_empty() {
        empty(Icon::Search, "Nothing matches", format!("No songs match “{}”.", c.filter))
    } else {
        tracklist::list(app, page, &c.list)
    };
    column![container(top).padding(PAGE), list].into()
}

fn finder<'a>(app: &'a App, page: Page, f: &'a crate::app::library::Finder) -> Element<'a, Message> {
    let input = text_input("Search for songs to add", &f.query)
        .id(iced::widget::Id::new("finder-input"))
        .on_input(move |q| m(Lib::FinderQuery(page, q)))
        .padding([8.0, theme::S3])
        .size(theme::T_BODY)
        .style(theme::input);
    let results = column(f.results.iter().enumerate().map(|(i, t)| {
        let artists = t.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
        row![
            cover(app, t.image.as_deref().map(|u| spotidwid_core::web::thumb(u, 64)), 36.0, false, Icon::Music),
            column![text(t.name.as_str()).size(theme::T_LABEL).font(SEMIBOLD).wrapping(text::Wrapping::None), text(artists).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None)].width(Length::Fill).clip(true),
            text(time(t.duration_ms)).size(theme::T_BODY).color(theme::DIM),
            button(text("Add").size(theme::T_BODY).font(SEMIBOLD)).padding([5.0, theme::S3 + 2.0]).style(theme::ghost).on_press(m(Lib::FinderAdd(page, i))),
        ]
        .spacing(theme::S3)
        .padding([theme::S1, 0.0])
        .align_y(Alignment::Center)
        .into()
    }));
    container(column![text("Let's find something for your playlist").size(theme::T_HEADING).font(SEMIBOLD), input, results].spacing(theme::S2).max_width(640))
        .padding(theme::S4)
        .style(|_| container::Style { background: Some(Background::Color(theme::well())), border: Border { radius: theme::RADIUS_SM.into(), width: if theme::clean() { 1.0 } else { 0.0 }, color: theme::border() }, ..Default::default() })
        .into()
}

// --- The playlist editor ------------------------------------------------------

pub fn editor(app: &App) -> Option<Element<'_, Message>> {
    let e = app.edit.as_ref()?;
    let c: Option<&Collection> = app.collection(e.page);
    let owned = c.is_some_and(|c| c.owned(app.me()));
    let picture: Element<'_, Message> = match &e.cover {
        Some((h, _)) => image(h.clone()).width(160).height(160).border_radius(8).into(),
        None => cover(app, c.and_then(|c| c.image.clone()), 160.0, false, Icon::ImagePlus),
    };
    let pick_label = if e.picking { "Opening…" } else { "Choose picture" };
    let picture = column![
        button(picture).padding(0).style(|_, _| button::Style::default()).on_press(m(Lib::PickCover)),
        button(row![icon(Icon::ImagePlus, 14.0, theme::DIM), text(pick_label).size(theme::T_SMALL).color(theme::DIM)].spacing(theme::S1 + 2.0).align_y(Alignment::Center))
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(m(Lib::PickCover)),
    ]
    .spacing(theme::S2)
    .align_x(Alignment::Center);
    let fields = column![
        text_input("Name", &e.name).id(iced::widget::Id::new("edit-name")).on_input(|s| m(Lib::EditName(s))).on_submit(m(Lib::SaveEdit)).padding(10).size(theme::T_LABEL).style(theme::input),
        text_input("Add an optional description", &e.description).on_input(|s| m(Lib::EditDescription(s))).on_submit(m(Lib::SaveEdit)).padding(10).size(theme::T_BODY).style(theme::input),
        text(format!("{}/300", e.description.chars().count())).size(theme::T_CAPTION).color(theme::FAINT),
    ]
    .spacing(theme::S2)
    .width(Length::Fill);
    let mut body = column![text("Edit details").size(theme::T_HEADING + 2.0).font(BOLD), row![picture, fields].spacing(theme::S4)].spacing(theme::S4);
    if owned {
        let motion = app.motion_on();
        let toggle = move |label: &'static str, note: &'static str, on: bool, f: fn(bool) -> Lib, i: Icon| -> Element<'_, Message> {
            row![
                icon(i, theme::ICON_ROW, theme::DIM),
                column![text(label).size(theme::T_LABEL), text(note).size(theme::T_SMALL).color(theme::DIM)].spacing(1).width(Length::Fill),
                crate::ui::switch::switch(on, motion).on_toggle(move |v| m(f(v))),
            ]
            .spacing(theme::S3)
            .align_y(Alignment::Center)
            .into()
        };
        body = body.push(toggle("Public", "Shown on your profile and in search.", e.public, Lib::EditPublic, if e.public { Icon::Globe } else { Icon::Lock }));
        body = body.push(toggle("Collaborative", "People you share it with can add songs.", e.collaborative, Lib::EditCollaborative, Icon::Users));
    }
    let mut buttons = row![].spacing(theme::S2).align_y(Alignment::Center);
    if owned {
        buttons = buttons.push(crate::ui::hold::hold("Delete", m(Lib::Delete)).danger(true));
    }
    buttons = buttons.push(Space::new().width(Length::Fill));
    buttons = buttons.push(button(text("Cancel").size(theme::T_LABEL)).padding([8.0, theme::S4]).style(theme::ghost).on_press(m(Lib::CancelEdit)));
    buttons = buttons.push(button(text(if e.saving { "Saving…" } else { "Save" }).size(theme::T_LABEL).font(SEMIBOLD)).padding([8.0, theme::S5]).style(theme::pill(theme::accent())).on_press_maybe((!e.saving).then_some(m(Lib::SaveEdit))));
    body = body.push(buttons);
    let dialog = container(body).padding(theme::S5).width(540).style(theme::popup);
    // The scrim closes the editor. Reporting a cursor over the dialog keeps
    // clicks on its empty parts from reaching the scrim below.
    let dialog = mouse_area(dialog).interaction(iced::mouse::Interaction::Idle);
    Some(iced::widget::stack![mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(theme::scrim)).on_press(m(Lib::CancelEdit)), container(dialog).center(Length::Fill)].into())
}

// --- Row menu -----------------------------------------------------------------------

pub fn menu(app: &App) -> Option<Element<'_, Message>> {
    let menu = app.menu.as_ref()?;
    let item = app.list(menu.page)?.items.get(menu.index)?;
    let me = app.me();
    let entry = |i: Icon, label: String, msg: Message| -> Element<'_, Message> {
        button(row![icon(i, theme::ICON_ROW, theme::DIM), text(label).size(theme::T_BODY)].spacing(theme::S3).align_y(Alignment::Center))
            .width(Length::Fill)
            .padding([7.0, theme::S3])
            .style(theme::row_button(false))
            .on_press(msg)
            .into()
    };
    let divider = || container(Space::new().height(1)).width(Length::Fill).style(|_| container::Style { background: Some(Background::Color(theme::border())), ..Default::default() });
    let act = |a: MenuAction| m(Lib::MenuAction(a));
    let episode = item.uri.starts_with("spotify:episode:");
    // Pages the row leads to, except the one it is on.
    let artists: Vec<_> = item.artists.iter().filter(|a| Sid::new(&a.id).is_some_and(|id| menu.page != Page::Artist(id))).take(3).collect();
    let show = item.show.as_ref().filter(|s| Sid::new(&s.id).is_some_and(|id| menu.page != Page::Show(id)));
    let content: Element<'_, Message> = {
        let liked = app.is_liked(&item.uri) == Some(true) || menu.page == Page::Liked;
        let mut col = column![
            entry(Icon::Play, "Play".into(), act(MenuAction::Play)),
            entry(Icon::ListMusic, "Play next".into(), act(MenuAction::PlayNext)),
            entry(Icon::ListPlus, "Add to queue".into(), act(MenuAction::AddToQueue)),
            divider(),
            entry(Icon::CirclePlus, "Add to playlist…".into(), act(MenuAction::SaveIn)),
        ]
        .spacing(2);
        if app.collection(menu.page).is_some_and(|c| c.editable(me) && !c.liked) {
            col = col.push(entry(Icon::Trash2, "Remove from this playlist".into(), act(MenuAction::RemoveFromPlaylist)));
        }
        if item.uri.starts_with("spotify:track:") {
            col = col.push(entry(if liked { Icon::CircleCheck } else { Icon::Heart }, if liked { "Remove from Liked Songs".into() } else { "Save to Liked Songs".into() }, act(MenuAction::Like(!liked))));
        }
        if episode {
            let saved = app.episode_saved(&item.uri).unwrap_or(false);
            col = col.push(entry(if saved { Icon::CircleCheck } else { Icon::Plus }, if saved { "Remove from Your Episodes".into() } else { "Save to Your Episodes".into() }, act(MenuAction::SaveEpisode(!saved))));
        }
        col = col.push(divider());
        for a in &artists {
            let label = if item.artists.len() == 1 { "Go to artist".to_string() } else { format!("Go to {}", a.name) };
            col = col.push(entry(Icon::User, label, act(MenuAction::GoToArtist(a.id.clone()))));
        }
        if let Some(s) = show {
            col = col.push(entry(Icon::Podcast, "Go to podcast".into(), act(MenuAction::GoToShow(s.id.clone()))));
        }
        if item.album.is_some() && !matches!(menu.page, Page::Album(_)) {
            col = col.push(entry(Icon::Disc3, "Go to album".into(), act(MenuAction::GoToAlbum)));
        }
        col = col.push(entry(Icon::Link, if episode { "Copy episode link".into() } else { "Copy song link".into() }, act(MenuAction::CopyLink)));
        col.into()
    };
    const W: f32 = 248.0;
    let est_h = 330.0 + 34.0 * (artists.len() + usize::from(show.is_some()) + usize::from(episode)) as f32;
    let x = menu.at.x.min(app.window_size.width - W - 12.0).max(8.0);
    let y = menu.at.y.min(app.window_size.height - est_h - 12.0).max(8.0);
    let card = container(content).padding(theme::S1 + 2.0).width(W).max_height(420).style(theme::popup);
    let card = mouse_area(card).interaction(iced::mouse::Interaction::Idle);
    // It opens out of the point that was right-clicked.
    let card = crate::ui::grow::grow(card, menu.at, app.motion_on());
    let placed = container(card).padding(Padding { left: x, top: y, right: 0.0, bottom: 0.0 });
    let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(m(Lib::MenuClose)).on_right_press(m(Lib::MenuClose));
    Some(iced::widget::stack![backdrop, placed].into())
}

// --- Drag ghost -----------------------------------------------------------------

/// The drag pill in the main window: for a drag that started there, or one
/// from the pop-out player while the pointer is over the main window.
pub fn ghost(app: &App) -> Option<Element<'_, Message>> {
    let d = app.drag.as_ref()?;
    let at = match (app.widget.dragging, d.across) {
        (false, None) => d.at,
        (true, Some(there)) => there,
        _ => return None,
    };
    ghost_in(app, app.window_size, at)
}

/// The drag pill in the pop-out player: the other way round.
pub fn widget_ghost(app: &App) -> Option<Element<'_, Message>> {
    let d = app.drag.as_ref()?;
    let at = match (app.widget.dragging, d.across) {
        (true, None) => d.at,
        (false, Some(there)) => there,
        _ => return None,
    };
    ghost_in(app, iced::Size::new(crate::app::widget::WIDTH, app.widget.drawer.window_height()), at)
}

/// The drag pill at `at`, kept inside a window of `window` size.
fn ghost_in(app: &App, window: iced::Size, at: Point) -> Option<Element<'_, Message>> {
    let d = app.drag.as_ref()?;
    let hint = match &d.target {
        Some(Target::Playlist(id)) => app.library.playlists().iter().find(|p| p.id == *id).map(|p| format!("Add to {}", p.name)),
        Some(Target::Liked) => Some(match d.payload {
            Payload::Tracks { .. } | Payload::Queue { .. } => "Add to Liked Songs".into(),
            Payload::Collection { .. } => "Save to Your Library".into(),
        }),
        Some(Target::Queue(list, at)) => Some(match (&d.payload, list, at) {
            (Payload::Queue { .. }, _, _) => "Move here".into(),
            (_, spotidwid_core::queue::List::Queue, 0) => "Play next".into(),
            (_, spotidwid_core::queue::List::Queue, _) => "Add to queue".into(),
            _ => "Add here".into(),
        }),
        Some(Target::Row(page, _)) => Some(match &d.payload {
            Payload::Tracks { from: Some((p, _)), .. } if p == page => "Move here".into(),
            _ => "Add here".into(),
        }),
        // Nothing under the pointer yet: say where songs can go.
        None => matches!(d.payload, Payload::Tracks { .. } | Payload::Queue { .. }).then(|| "Drop on a playlist".to_string()),
    };
    let mut body = row![icon(Icon::Music, 14.0, theme::accent()), text(d.payload.label()).size(theme::T_BODY).font(SEMIBOLD).wrapping(text::Wrapping::None)].spacing(theme::S2).align_y(Alignment::Center);
    let mut hint_w = 0.0;
    if let Some(h) = hint {
        hint_w = theme::S2 + line_width(&h, theme::T_SMALL, iced::Font::default());
        body = body.push(text(h).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None));
    }
    // Keep the pill inside the window: near the right or bottom edge it slides back under the cursor.
    let width = (theme::S3 * 2.0 + 14.0 + theme::S2 + line_width(&d.payload.label(), theme::T_BODY, SEMIBOLD) + hint_w).min(320.0);
    let left = (at.x + 14.0).min(window.width - width - theme::S2).max(0.0);
    let top = (at.y + 10.0).min(window.height - 40.0).max(0.0);
    let pill = container(body).padding([6.0, theme::S3]).max_width(320).clip(true).style(theme::popup);
    Some(container(pill).padding(Padding { left, top, right: 0.0, bottom: 0.0 }).into())
}

/// How wide one line of text is when drawn unwrapped.
fn line_width(content: &str, size: f32, font: iced::Font) -> f32 {
    use iced::advanced::text::Paragraph as _;
    type Paragraph = <iced::Renderer as iced::advanced::text::Renderer>::Paragraph;
    Paragraph::with_text(iced::advanced::text::Text {
        content,
        bounds: iced::Size::INFINITE,
        size: iced::Pixels(size),
        line_height: text::LineHeight::default(),
        font,
        align_x: iced::advanced::text::Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
    })
    .min_bounds()
    .width
}
