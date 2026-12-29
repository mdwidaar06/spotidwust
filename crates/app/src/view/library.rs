//! Your Library, Search, playlist and album pages, the playlist editor and
//! the drag ghost.
use crate::ui::drop::drop;
use super::{icon, icon_button, icon_filled, keyed, time, tip_for, tracklist, BOLD, SEMIBOLD};
use crate::app::shown::{folder, Cells, LibLook, LibView, Line, TILE_PAD};
use crate::app::library::{Collection, Entry, EntryKind, Lib, LibSort, LibTab, Payload, SearchTab, Target, TrackSort, ENTRY_HEIGHT};
use crate::app::similar::{More, SHOWN};
use crate::app::{App, Message, Page, Sid};
use crate::ui::grab::grab;
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::{button, column, container, image, mouse_area, responsive, row, scrollable, text, text_input, Space};
use iced::{gradient, Alignment, Background, Border, Color, Element, Font, Length, Padding, Point, Radians};

pub(super) const PAGE: Padding = Padding { top: 20.0, right: 24.0, bottom: 12.0, left: 24.0 };
pub(super) const CARD: f32 = 148.0;

fn m(l: Lib) -> Message {
    Message::Lib(l)
}

// --- Shared pieces -----------------------------------------------------------

/// A cover from the cache, or a quiet placeholder with an icon.
pub(super) fn cover<'a>(app: &'a App, url: Option<String>, size: f32, round: bool, placeholder: Icon) -> Element<'a, Message> {
    let radius = if round { size / 2.0 } else if size > 100.0 { 8.0 } else { 4.0 };
    // A thumbnail is enough for a row; anything bigger gets a sharp one.
    let picture = url.and_then(|u| if size > 48.0 { app.covers.card(&u).cloned() } else { app.covers.thumb(Some(&u)) });
    match picture {
        Some(h) => image(h).width(size).height(size).border_radius(theme::round(radius)).into(),
        None => container(icon(placeholder, (size * 0.38).clamp(14.0, 48.0), theme::faint()))
            .center(size)
            .style(move |_| container::Style { background: Some(Background::Color(theme::well())), border: Border { radius: theme::round(radius).into(), ..Border::default() }, ..Default::default() })
            .into(),
    }
}

pub(super) fn placeholder_icon(kind: EntryKind) -> Icon {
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
        theme::radius_sm()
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
            border: Border { radius: theme::round(radius).into(), ..Border::default() },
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

pub(super) fn section_title<'a>(t: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(t).size(theme::T_HEADING + 2.0).font(BOLD).into()
}

fn empty<'a>(i: Icon, heading: &'a str, body: String) -> Element<'a, Message> {
    container(
        column![icon(i, 36.0, theme::faint()), text(heading).size(theme::T_HEADING).font(SEMIBOLD), text(body).size(theme::T_BODY).color(theme::dim()).align_x(Alignment::Center)]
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
            one_line(e.name.as_str()).size(theme::T_LABEL).color(if active { theme::accent() } else { theme::text() }).font(SEMIBOLD),
            one_line(e.sub.as_str()).size(theme::T_SMALL).color(theme::dim())
        ]
        .spacing(1)
        .width(Length::Fill)
        .clip(true),
    ]
    .spacing(theme::S3)
    .align_y(Alignment::Center);
    let b = button(container(content).height(ENTRY_HEIGHT).align_y(Alignment::Center)).width(Length::Fill).padding([0.0, theme::S2]).style(theme::row_button(active)).on_press(super::open(e));
    let mut g = grab(b).on_context(super::on_entry(e));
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
        one_line(e.name.as_str()).size(theme::T_LABEL).font(SEMIBOLD),
        one_line(e.sub.as_str()).size(theme::T_SMALL).color(theme::dim()),
    ]
    .spacing(theme::S1 + 2.0)
    .width(CARD - 16.0)
    .clip(true);
    let b = button(body).padding(theme::S2).width(CARD).style(theme::row_button(false)).on_press(super::open(e));
    let mut area = mouse_area(b);
    if matches!(e.kind, EntryKind::Album | EntryKind::Playlist) {
        area = area.on_double_click(m(Lib::PlayCollection(e.kind, e.id.clone(), false)));
    }
    let mut g = grab(area).on_context(super::on_entry(e));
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
    col.push(Space::new().height((entries.len() - w.end) as f32 * ENTRY_HEIGHT + super::foot()).into());
    // Thumbnails line up with the page title; the hover fill reaches 8 px past.
    let list = scrollable(column(col).padding([0.0, theme::S4]))
        .id(page.scroll_id())
        .on_scroll(move |v| m(on_scroll(v)))
        .style(theme::scroll).auto_scroll(true)
        .height(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

// --- Your Library -----------------------------------------------------------------

/// How the library is shown: what `side` picks, the sidebar or its page.
pub(super) fn views<'a>(side: bool, look: &LibLook) -> Element<'a, Message> {
    super::choice::segmented(LibView::ALL.iter().map(|v| (v.label(), m(Lib::View(side, *v)))).collect(), look.view as usize)
}

pub(super) fn sorts<'a>(side: bool, look: &LibLook) -> Element<'a, Message> {
    super::choice::segmented(LibSort::ALL.iter().map(|s| (s.label(), m(Lib::Sort(side, *s)))).collect(), LibSort::ALL.iter().position(|s| *s == look.sort).unwrap_or(0))
}

pub(super) fn sizes<'a>(side: bool, look: &LibLook, width: f32) -> Element<'a, Message> {
    let track = crate::ui::slider::slider(look.size(), move |v| m(Lib::Size(side, v))).on_release(|_| m(Lib::SizeDone)).width(width).height(16.0).color(theme::accent());
    super::tip_for(track, "Size")
}

/// The lines of the library near those on screen, with room for the others.
pub(super) fn lines<'a>(app: &'a App, cells: Cells, lines: &[Line], list: &'a [Entry], rows: &crate::app::library::Rows, page: bool) -> Element<'a, Message> {
    let w = cells.window(rows, lines.len());
    let shown = lines[w.clone()].chunks(cells.across).map(|chunk| {
        if cells.across == 1 {
            return line(app, cells, chunk[0], list, page);
        }
        let mut tiles = row(chunk.iter().map(|l| container(line(app, cells, *l, list, page)).width(Length::FillPortion(1)).into()));
        for _ in chunk.len()..cells.across {
            tiles = tiles.push(Space::new().width(Length::FillPortion(1)));
        }
        tiles.into()
    });
    let above = Space::new().height((w.start / cells.across) as f32 * cells.row);
    let below = Space::new().height((cells.rows(lines.len()) - cells.rows(w.end)) as f32 * cells.row);
    column![above].extend(shown).push(below).into()
}

/// One of them: a playlist, a folder, or Liked Songs.
fn line<'a>(app: &'a App, cells: Cells, line: Line, list: &'a [Entry], page: bool) -> Element<'a, Message> {
    let text_only = cells.view == LibView::Compact && !cells.bare;
    let grid = cells.view == LibView::Grid && !cells.bare;
    let art = |entry: Option<&'a Entry>| match (line, entry) {
        (_, Some(e)) => cover(app, e.thumb(), cells.cover, e.kind == EntryKind::Artist, placeholder_icon(e.kind)),
        (Line::Liked, _) => liked_art(cells.cover),
        _ => container(icon(Icon::Folder, (cells.cover * 0.45).clamp(16.0, 56.0), theme::dim())).center(cells.cover).style(theme::rounded(6.0, theme::well())).into(),
    };
    let entry = if let Line::Entry { at, .. } = line { Some(&list[at]) } else { None };
    let (depth, pinned, active, open): (u8, bool, bool, Message) = match line {
        Line::Liked => (0, true, app.page == Page::Liked, Message::Go(Page::Liked)),
        Line::Entry { depth, pinned, .. } => (depth, pinned, entry.is_some_and(|e| e.page() == Some(app.page)), entry.map_or(Message::Go(Page::Library), super::open)),
        Line::Folder { at, depth, .. } => (depth, false, false, m(Lib::Folder(folder(&app.library.marks, at).0.to_string()))),
    };
    let name = match line {
        Line::Liked => "Liked Songs",
        Line::Entry { .. } => entry.map_or("", |e| e.name.as_str()),
        Line::Folder { at, .. } => folder(&app.library.marks, at).1,
    };
    let sub = match line {
        Line::Liked => match app.liked_count() {
            1 => "Playlist · 1 song".into(),
            count => format!("Playlist · {count} songs"),
        },
        Line::Entry { .. } => entry.map(|e| if page { e.sub.clone() } else { e.creator.clone() }).unwrap_or_default(),
        Line::Folder { holds: 1, .. } => "Folder · 1 playlist".into(),
        Line::Folder { holds, .. } => format!("Folder · {holds} playlists"),
    };
    let color = if active { theme::accent() } else { theme::text() };
    let pin = |size: f32| pinned.then(|| icon_filled(Icon::Pin, size, theme::accent()));
    let chevron = || match line {
        Line::Folder { open, .. } => Some(icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }, 14.0, theme::faint())),
        _ => None,
    };
    // As deep as it is in folders, but never so far that no name fits.
    let indent = f32::from(depth.min(4)) * 14.0;
    let (large, small) = if page { (theme::T_LABEL, theme::T_SMALL) } else { (theme::T_BODY, theme::T_CAPTION) };
    let below = row![pin(10.0), one_line(sub).size(small).color(theme::dim())].spacing(theme::S1).align_y(Alignment::Center);
    let b: Element<'a, Message> = if cells.bare {
        let b = button(container(art(entry)).center(Length::Fill)).width(Length::Fill).height(cells.row).padding(0).style(theme::row_button(active)).on_press(open);
        super::tip_side(b, name)
    } else if grid {
        let names = row![one_line(name).size(large).font(SEMIBOLD).color(color).width(Length::Fill)].push(chevron()).align_y(Alignment::Center);
        let tile = column![art(entry), column![names, below].spacing(1)].spacing(theme::S1 + 2.0).width(cells.cover).clip(true);
        button(container(tile).center_x(Length::Fill)).width(Length::Fill).height(cells.row).padding(Padding { top: TILE_PAD, ..Padding::ZERO }).style(theme::row_button(active)).on_press(open).into()
    } else {
        let body: Element<'a, Message> = if text_only {
            let what = row![pin(10.0), one_line(name).size((cells.row * 0.45).clamp(11.0, 17.0)).color(color).width(Length::Fill)].spacing(theme::S1 + 2.0).align_y(Alignment::Center);
            what.push(chevron()).into()
        } else {
            let names = column![one_line(name).size(large).color(color).font(if page { SEMIBOLD } else { Font::DEFAULT }), below].spacing(if page { 1 } else { 0 }).width(Length::Fill).clip(true);
            row![art(entry), names].push(chevron()).spacing(if page { theme::S3 } else { theme::S2 + 2.0 }).align_y(Alignment::Center).into()
        };
        button(container(body).height(cells.row).align_y(Alignment::Center).clip(true)).width(Length::Fill).padding(Padding { left: theme::S2 + indent, right: theme::S2, ..Padding::ZERO }).style(theme::row_button(active)).on_press(open).into()
    };
    // Songs dropped on a playlist are added to it, on Liked Songs saved.
    let target = match (line, entry) {
        (Line::Liked, _) => Some(Target::Liked),
        (_, Some(e)) if e.kind == EntryKind::Playlist => Some(Target::Playlist(e.id.clone())),
        _ => None,
    };
    let b = match target {
        Some(target) => drop_zone(app, b, target),
        None => b,
    };
    let Some(e) = entry else { return b };
    let mut g = grab(b).on_context(super::on_entry(e));
    if let Some(payload) = e.payload() {
        g = g.on_drag(move |p| m(Lib::DragBegin(payload.clone(), p)));
    }
    g.into()
}

/// The tabs and the filter of Your Library fit on one line from this width.
const LIBRARY_BAR_ONE_LINE: f32 = 600.0;

pub fn library(app: &App) -> Element<'_, Message> {
    let lib = &app.library;
    let new = button(row![icon(Icon::Plus, theme::ICON_ROW, theme::text()), text("New playlist").size(theme::T_BODY).font(SEMIBOLD)].spacing(theme::S2).align_y(Alignment::Center))
        .padding([6.0, theme::S3 + 2.0])
        .style(theme::ghost)
        .on_press(m(Lib::NewPlaylist));
    let head = row![title("Your Library"), Space::new().width(Length::Fill), new].align_y(Alignment::Center);
    // Tabs and the filter, then how it's shown: on two lines when they fit, else on three.
    let bar = iced::widget::responsive(move |size| {
        let wide = size.width >= LIBRARY_BAR_ONE_LINE;
        let filter = text_input("Filter", &lib.filter)
            .on_input(|s| m(Lib::Filter(s)))
            .padding([6.0, theme::S3])
            .size(theme::T_BODY)
            .width(if wide { Length::Fixed(180.0) } else { Length::Fill })
            .style(theme::input);
        let sort = sorts(false, &lib.look);
        let tabs = chips(&LibTab::ALL, lib.tab, LibTab::label, |t| m(Lib::Tab(t)));
        if wide {
            let views = row![views(false, &lib.look), Space::new().width(theme::S1), sizes(false, &lib.look, 140.0), Space::new().width(Length::Fill), sort];
            column![row![tabs, Space::new().width(Length::Fill), filter].align_y(Alignment::Center), views.spacing(theme::S2).align_y(Alignment::Center)].spacing(theme::S2).into()
        } else {
            let views = row![views(false, &lib.look), sizes(false, &lib.look, 90.0)].spacing(theme::S2).align_y(Alignment::Center);
            column![tabs, row![filter, sort].spacing(theme::S2).align_y(Alignment::Center), views].spacing(theme::S2).into()
        }
    })
    .height(Length::Shrink);

    let list = lib.current();
    let none = lib.shown.is_empty();
    let body: Element<'_, Message> = if lib.loading && none {
        tracklist::skeleton()
    } else if none && !lib.filter.is_empty() {
        empty(Icon::Search, "Nothing matches", format!("Nothing in your {} matches “{}”.", lib.tab.label().to_lowercase(), lib.filter))
    } else if none && lib.tab != LibTab::Podcasts {
        empty(Icon::LibraryBig, "Nothing here yet", format!("{} you save on Spotify show up here.", lib.tab.label()))
    } else {
        let lead = lib.tab == LibTab::Podcasts && lib.filter.is_empty();
        responsive(move |size| {
            let cells = Cells::of(&lib.look, size.width - theme::S4 * 2.0, true);
            let body = column![lead.then(|| super::browse::episodes_row(app)), lines(app, cells, &lib.shown, list, &lib.rows, true), Space::new().height(super::foot())].padding([0.0, theme::S4]);
            let list = scrollable(body).id(Page::Library.scroll_id()).on_scroll(|v| m(Lib::Scrolled(v))).style(theme::scroll).auto_scroll(true).height(Length::Fill);
            crate::ui::bounce::bounce(list, app.motion_on()).into()
        })
        .into()
    };
    column![container(column![head, bar].spacing(theme::S3)).padding(PAGE), body].into()
}

/// A place to drop songs: outlined while something is dragged over it.
fn drop_zone<'a>(app: &App, content: impl Into<Element<'a, Message>>, target: Target) -> Element<'a, Message> {
    let over = app.drag.as_ref().is_some_and(|d| d.target.as_ref() == Some(&target));
    let body = container(content).style(move |_| super::drop_style(over));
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
        let home = scrollable(container(search_home(app)).padding(Padding { top: 0.0, bottom: super::foot(), ..PAGE })).style(theme::scroll).auto_scroll(true).height(Length::Fill);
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
            scrollable(container(search_all(app)).padding(Padding { top: 0.0, bottom: super::foot(), ..PAGE })).id(Page::Search.scroll_id()).style(theme::scroll).auto_scroll(true).height(Length::Fill),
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
            text(keyed("Type above, or paste a Spotify link to a song, album, playlist, artist or podcast. Press Ctrl K any time to come back here.")).size(theme::T_BODY).color(theme::dim()),
        );
    } else {
        let recent = row(app.prefs.recent_searches.iter().map(|q| {
            let main = button(row![icon(Icon::Clock, 14.0, theme::dim()), text(q.as_str()).size(theme::T_BODY)].spacing(theme::S2).align_y(Alignment::Center))
                .padding(Padding { top: 6.0, right: 4.0, bottom: 6.0, left: theme::S3 })
                .style(|_, _| button::Style { text_color: theme::text(), ..Default::default() })
                .on_press(m(Lib::Recent(q.clone())));
            let x = button(icon(Icon::X, 12.0, theme::faint())).padding([6.0, theme::S2]).style(|_, _| button::Style::default()).on_press(m(Lib::ForgetRecent(Some(q.clone()))));
            container(row![main, x].align_y(Alignment::Center)).style(|_| container::Style { background: Some(Background::Color(theme::well())), border: Border { radius: theme::round(999.0).into(), ..Border::default() }, ..Default::default() }).into()
        }))
        .spacing(theme::S2)
        .wrap();
        let clear = button(text("Clear").size(theme::T_SMALL).color(theme::dim())).padding(0).style(|_, _| button::Style::default()).on_press(m(Lib::ForgetRecent(None)));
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
        Some(top_result(app, a.thumb(), true, a.name.clone(), "Artist".into(), super::open(a), None, None))
    } else if let Some(al) = s.albums.first().filter(|a| a.name.to_lowercase() == q) {
        Some(top_result(app, al.thumb(), false, al.name.clone(), al.sub.clone(), super::open(al), Some(m(Lib::PlayCollection(EntryKind::Album, al.id.clone(), false))), al.payload()))
    } else if let Some(t) = s.songs.items.first() {
        let open = t.album.as_ref().and_then(|a| Sid::new(&a.id)).map(|id| m(Lib::Open(Page::Album(id)))).unwrap_or(Message::PlayRow(Page::Search, 0));
        let artists = crate::app::mini::artists(t);
        let payload = Payload::Tracks { uris: vec![t.uri.clone()], label: t.name.clone(), from: None };
        Some(top_result(app, t.image.as_deref().map(crate::covers::thumb_url), false, t.name.clone(), format!("Song · {artists}"), open, Some(Message::PlayRow(Page::Search, 0)), Some(payload)))
    } else {
        s.artists.first().map(|a| top_result(app, a.thumb(), true, a.name.clone(), "Artist".into(), super::open(a), None, None))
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
    let body = column![cover(app, image, 92.0, round, if round { Icon::User } else { Icon::Music }), one_line(name).size(theme::T_TITLE).font(BOLD), one_line(sub).size(theme::T_BODY).color(theme::dim())]
        .spacing(theme::S2)
        .clip(true);
    let b = button(container(body).padding(theme::S4).width(Length::Fill)).padding(0).width(Length::Fill).style(theme::well_button);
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
        return super::browse::failed(Icon::ListMusic, "This didn't load", e, page);
    }
    let me = app.me();
    let art: Element<'_, Message> = if c.liked { liked_art(152.0) } else { cover(app, c.image.clone(), 152.0, false, placeholder_icon(c.kind)) };
    let art: Element<'_, Message> = if c.owned(me) { tip_for(mouse_area(art).on_press(m(Lib::Edit(page))).interaction(iced::mouse::Interaction::Pointer), "Edit details") } else { art };
    let eyebrow = c.eyebrow();
    let count = c.all.len();
    let songs = if count == 1 { "1 song".to_string() } else { format!("{count} songs") };
    let mut meta: Vec<String> = Some(c.owner.clone()).filter(|o| !o.is_empty() && c.artists.is_empty()).into_iter().collect();
    if !c.year.is_empty() {
        meta.push(c.year.clone());
    }
    if c.followers > 0 {
        meta.push(format!("{} saves", c.followers));
    }
    meta.push(format!("{songs}, {}", crate::app::library::long_duration(c.duration_ms())));
    let mut info = column![text(eyebrow).size(theme::T_CAPTION).color(theme::dim()).font(SEMIBOLD), title(c.name.as_str())].spacing(theme::S1);
    if !c.description.is_empty() {
        info = info.push(text(c.description.as_str()).size(theme::T_BODY).color(theme::dim()).wrapping(text::Wrapping::WordOrGlyph));
    }
    let meta = text(meta.join(" · ")).size(theme::T_SMALL).color(theme::dim());
    if c.artists.is_empty() {
        info = info.push(meta);
    } else {
        // Each of an album's artists opens their page.
        let mut line = row![];
        for (i, a) in c.artists.iter().enumerate() {
            if i > 0 {
                line = line.push(text(", ").size(theme::T_SMALL).color(theme::dim()));
            }
            line = line.push(tracklist::link(a.name.as_str(), Sid::new(&a.id).map(Page::Artist)));
        }
        info = info.push(line.push(text(" · ").size(theme::T_SMALL).color(theme::dim())).push(meta).wrap());
    }
    let header = row![art, info.width(Length::Fill)].spacing(theme::S5).align_y(Alignment::End);

    let playing_this = app.player.playing && !c.uri.is_empty() && app.queue.context_uri.as_deref() == Some(c.uri.as_str());
    let play = super::browse::play_button(playing_this, (count > 0).then(|| m(Lib::PlayAll(page, false))));
    let mut actions = row![play, icon_button(Icon::Shuffle, "Shuffle play", m(Lib::PlayAll(page, true)), false)].spacing(theme::S2).align_y(Alignment::Center);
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
        actions = actions.push(super::copy_link(app, &c.uri));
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
        actions = actions.push(drop(sorts.to_vec(), Some(c.sort), move |s| m(Lib::CollSort(page, s)), 150.0, app.motion_on()));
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
        let artists = crate::app::mini::artists(t);
        row![
            cover(app, t.image.as_deref().map(crate::covers::thumb_url), 36.0, false, Icon::Music),
            column![one_line(t.name.as_str()).size(theme::T_LABEL).font(SEMIBOLD), one_line(artists).size(theme::T_SMALL).color(theme::dim())].width(Length::Fill).clip(true),
            text(time(t.duration_ms)).size(theme::T_BODY).color(theme::dim()),
            button(text("Add").size(theme::T_BODY).font(SEMIBOLD)).padding([5.0, theme::S3 + 2.0]).style(theme::ghost).on_press(m(Lib::FinderAdd(page, i))),
        ]
        .spacing(theme::S3)
        .padding([theme::S1, 0.0])
        .align_y(Alignment::Center)
        .into()
    }));
    container(column![text("Let's find something for your playlist").size(theme::T_HEADING).font(SEMIBOLD), input, results].spacing(theme::S2).max_width(640))
        .padding(theme::S4)
        .style(theme::well_box)
        .into()
}

/// Room above the recommended songs, and their heading.
const SUGGEST_HEAD: f32 = 72.0;

/// Songs to add, under a playlist. `near`: they may be on screen, else only
/// their room is kept.
pub fn suggestions<'a>(app: &'a App, page: Page, more: &'a More, near: bool) -> Element<'a, Message> {
    let height = SUGGEST_HEAD + SHOWN as f32 * ENTRY_HEIGHT;
    if !near {
        return Space::new().height(height).into();
    }
    let others = icon_button(Icon::RefreshCw, "Suggest others", m(Lib::SuggestOthers(page)), false);
    let heading = column![text("Recommended songs").size(theme::T_HEADING).font(SEMIBOLD), text("They go with what's in this playlist.").size(theme::T_SMALL).color(theme::dim())].width(Length::Fill);
    let head = container(row![heading, others].align_y(Alignment::Center)).height(SUGGEST_HEAD).align_y(Alignment::End).padding([theme::S2, theme::S2]);
    let rows = more.shown().iter().map(|t| {
        let song = row![
            cover(app, t.image.as_deref().map(crate::covers::thumb_url), 36.0, false, Icon::Music),
            column![one_line(t.name.as_str()).size(theme::T_LABEL).font(SEMIBOLD), one_line(crate::app::mini::artists(t)).size(theme::T_SMALL).color(theme::dim())].width(Length::Fill).clip(true),
            text(time(t.duration_ms)).size(theme::T_BODY).color(theme::dim()),
            tip_for(button(text("Add").size(theme::T_BODY).font(SEMIBOLD)).padding([5.0, theme::S3 + 2.0]).style(theme::ghost).on_press(m(Lib::SuggestAdd(page, t.uri.clone()))), "Add to this playlist"),
        ]
        .spacing(theme::S3)
        .align_y(Alignment::Center);
        button(container(song).height(ENTRY_HEIGHT).align_y(Alignment::Center)).width(Length::Fill).padding([0.0, theme::S2]).style(theme::row_button(false)).on_press(m(Lib::SuggestPlay(page, t.uri.clone()))).into()
    });
    container(column![head, column(rows)]).height(height).into()
}

// --- The playlist editor ------------------------------------------------------

pub fn editor(app: &App) -> Option<Element<'_, Message>> {
    let e = app.edit.as_ref()?;
    let c: Option<&Collection> = app.collection(e.page);
    let owned = c.is_some_and(|c| c.owned(app.me()));
    let picture: Element<'_, Message> = match &e.cover {
        Some((h, _)) => image(h.clone()).width(160).height(160).border_radius(theme::round(8.0)).into(),
        None => cover(app, c.and_then(|c| c.image.clone()), 160.0, false, Icon::ImagePlus),
    };
    let pick_label = if e.picking { "Opening…" } else { "Choose picture" };
    let picture = column![
        button(picture).padding(0).style(|_, _| button::Style::default()).on_press(m(Lib::PickCover)),
        button(row![icon(Icon::ImagePlus, 14.0, theme::dim()), text(pick_label).size(theme::T_SMALL).color(theme::dim())].spacing(theme::S1 + 2.0).align_y(Alignment::Center))
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(m(Lib::PickCover)),
    ]
    .spacing(theme::S2)
    .align_x(Alignment::Center);
    let fields = column![
        text_input("Name", &e.name).id(iced::widget::Id::new("edit-name")).on_input(|s| m(Lib::EditName(s))).on_submit(m(Lib::SaveEdit)).padding(10).size(theme::T_LABEL).style(theme::input),
        text_input("Add an optional description", &e.description).on_input(|s| m(Lib::EditDescription(s))).on_submit(m(Lib::SaveEdit)).padding(10).size(theme::T_BODY).style(theme::input),
        text(format!("{}/300", e.description.chars().count())).size(theme::T_CAPTION).color(theme::dim()),
    ]
    .spacing(theme::S2)
    .width(Length::Fill);
    let mut body = column![text("Edit details").size(theme::T_HEADING + 2.0).font(BOLD), row![picture, fields].spacing(theme::S4)].spacing(theme::S4);
    if owned {
        let motion = app.motion_on();
        let toggle = move |label: &'static str, note: &'static str, on: bool, f: fn(bool) -> Lib, i: Icon| -> Element<'_, Message> {
            row![
                icon(i, theme::ICON_ROW, theme::dim()),
                column![text(label).size(theme::T_LABEL), text(note).size(theme::T_SMALL).color(theme::dim())].spacing(1).width(Length::Fill),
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
    let dialog = super::floating("editor", theme::radius(), container(body).padding(theme::S5).width(540));
    // The scrim closes the editor. Reporting a cursor over the dialog keeps
    // clicks on its empty parts from reaching the scrim below.
    let dialog = mouse_area(dialog).interaction(iced::mouse::Interaction::Idle);
    Some(iced::widget::stack![mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(theme::scrim)).on_press(m(Lib::CancelEdit)), container(dialog).center(Length::Fill)].into())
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
    let mut body = row![icon(Icon::Music, 14.0, theme::accent()), one_line(d.payload.label()).size(theme::T_BODY).font(SEMIBOLD)].spacing(theme::S2).align_y(Alignment::Center);
    let mut hint_w = 0.0;
    if let Some(h) = hint {
        hint_w = theme::S2 + line_width(&h, theme::T_SMALL, iced::Font::default());
        body = body.push(one_line(h).size(theme::T_SMALL).color(theme::dim()));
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
