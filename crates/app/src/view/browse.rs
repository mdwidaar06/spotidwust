//! Artist and podcast pages, Your Episodes and Your top music, and the ways
//! in: shortcuts on Home and Your Episodes at the top of Your Library's
//! podcasts.
use super::library::{chips, cover, liked_art, section_title, title, CARD, PAGE};
use super::{bead, icon, icon_button, icon_filled, tip_for, tracklist, BOLD, SEMIBOLD};
use crate::app::browse::{self as state, ArtistPage, Browse, EpisodeInfo, Episodes, Order, Range, Release, ShowPage, EPISODE_ROW, GRID_MAX, POPULAR};
use crate::app::library::{long_duration, Entry, EntryKind, Lib, Payload, ENTRY_HEIGHT};
use crate::app::menu::{Mnu, On};
use crate::app::{App, Message, Page, Sid};
use crate::ui::grab::grab;
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::text::LineHeight;
use iced::widget::{button, column, container, image, mouse_area, responsive, row, scrollable, sensor, text, Space};
use iced::{gradient, Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Radians, Shadow};
use spotidwid_core::auth::Kind;
use spotidwid_core::queue::Item;
use spotidwid_core::web::open_url_of;
use spotidwid_core::Transport;
use std::borrow::Borrow;

/// The round artist picture in the header.
const ARTIST_ART: f32 = 176.0;
/// Artist names: larger than other page titles, as on Spotify.
const ARTIST_NAME: f32 = 40.0;
/// Podcast pictures in the header.
const SHOW_ART: f32 = 152.0;
/// Episode covers in rows.
const EPISODE_ART: f32 = 96.0;
/// Shortcut tiles on Home.
const TILE: f32 = 56.0;
/// Description text: 13 px with a little air between lines.
const LINE: f32 = theme::T_BODY * 1.4;
/// Lines of a podcast description before "Show more".
const ABOUT_LINES: f32 = 3.0;
/// The latest release card, beside the popular songs on wide pages.
const LATEST: f32 = 300.0;
/// Page width from which the popular songs and the latest release sit side by side.
const SIDE_BY_SIDE: f32 = 860.0;

fn m(b: Browse) -> Message {
    Message::Browse(b)
}

// --- Shared pieces -----------------------------------------------------------

/// Left and right padding.
fn sides(left: f32, right: f32) -> Padding {
    Padding { top: 0.0, right, bottom: 0.0, left }
}

/// Rows and cards sit a little wider than the headings: their own padding
/// lines their contents up with the text above.
fn rows_pad() -> Padding {
    sides(PAGE.left - theme::S2, PAGE.right - theme::S2)
}

/// How many cards fit across `width`.
fn fit(width: f32) -> usize {
    (((width + theme::S1) / (CARD + theme::S1)).floor() as usize).max(1)
}

/// The big round play button of page headers.
pub(super) fn play_button<'a>(playing: bool, message: Option<Message>) -> Element<'a, Message> {
    let b = button(container(icon_filled(if playing { Icon::Pause } else { Icon::Play }, 20.0, theme::on(theme::accent()))).center(44))
        .padding(0)
        .style(|_, st| {
            let mut s = theme::pill(theme::accent())(&iced::Theme::Dark, st);
            s.border.radius = theme::round(22.0).into();
            s
        })
        .on_press_maybe(message);
    tip_for(b, if playing { "Pause" } else { "Play" })
}

/// Follow or Following: an outlined pill, waiting until Spotify says which.
fn follow_button<'a>(page: Page, following: Option<bool>) -> Element<'a, Message> {
    button(text(if following == Some(true) { "Following" } else { "Follow" }).size(theme::T_BODY).font(SEMIBOLD))
        .padding([6.0, theme::S4])
        .style(theme::ghost)
        .on_press_maybe(following.is_some().then_some(m(Browse::Follow(page))))
        .into()
}

/// A quiet text button: "Show more", "Show all".
fn text_button<'a>(label: &'a str, message: Message) -> Element<'a, Message> {
    button(text(label).size(theme::T_BODY).font(SEMIBOLD))
        .padding([theme::S1, 0.0])
        .style(|_, st| button::Style {
            text_color: if matches!(st, button::Status::Hovered | button::Status::Pressed) { theme::TEXT } else { theme::DIM },
            ..button::Style::default()
        })
        .on_press(message)
        .into()
}

/// A round picture, cropped to fill the circle (artists).
fn round<'a>(app: &'a App, url: Option<String>, size: f32) -> Element<'a, Message> {
    match url.and_then(|u| app.covers.get(&u).cloned()) {
        Some(h) => image(h).width(size).height(size).content_fit(ContentFit::Cover).border_radius(size / 2.0).into(),
        None => cover(app, None, size, true, Icon::User),
    }
}

/// An explanation in the middle of the page, with an optional action.
fn notice<'a>(i: Icon, heading: &'a str, body: String, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let mut col = column![
        icon(i, 36.0, theme::FAINT),
        text(heading).size(theme::T_HEADING).font(SEMIBOLD),
        text(body).size(theme::T_BODY).color(theme::DIM).align_x(Alignment::Center)
    ]
    .spacing(theme::S2)
    .align_x(Alignment::Center)
    .max_width(400);
    if let Some(a) = action {
        col = col.push(Space::new().height(theme::S1)).push(a);
    }
    container(col).center_x(Length::Fill).padding([48.0, 0.0]).into()
}

/// Something didn't load: what Spotify said, and a way to try again.
pub(super) fn failed<'a>(i: Icon, heading: &'a str, e: &str, page: Page) -> Element<'a, Message> {
    let retry = button(text("Try again").size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::ghost).on_press(m(Browse::Retry(page)));
    notice(i, heading, e.to_string(), Some(retry.into()))
}

fn bar<'a>(w: f32, h: f32) -> Element<'a, Message> {
    container(Space::new()).width(w).height(h).style(theme::rounded(h / 2.0, theme::well())).into()
}

/// Grey shapes while a page loads.
fn loading<'a>(round: bool) -> Element<'a, Message> {
    let size = if round { ARTIST_ART } else { SHOW_ART };
    let art = container(Space::new()).width(size).height(size).style(theme::rounded(if round { size / 2.0 } else { 8.0 }, theme::well()));
    let head = row![art, column![bar(64.0, 10.0), bar(300.0, 30.0), bar(180.0, 10.0)].spacing(theme::S3)].spacing(theme::S5).align_y(Alignment::End);
    column![container(head).padding(PAGE), Space::new().height(56), tracklist::skeleton()].into()
}

/// Grey rows while songs load.
fn skeleton_rows<'a>(n: usize) -> Element<'a, Message> {
    column((0..n).map(|i| {
        row![container(Space::new()).width(36).height(36).style(theme::rounded(4.0, theme::well())), column![bar(170.0 + (i % 3) as f32 * 40.0, 10.0), bar(110.0, 10.0)].spacing(8)]
            .spacing(theme::S3)
            .align_y(Alignment::Center)
            .height(crate::app::ROW_HEIGHT)
            // Where a row's padding and number column end.
            .padding(sides(theme::S2 + 24.0 + theme::S3, 0.0))
            .into()
    }))
    .into()
}

/// A grey card while a shelf loads, spaced like real ones.
fn card_skeleton<'a>() -> Element<'a, Message> {
    let art = container(Space::new()).width(CARD - 16.0).height(CARD - 16.0).style(theme::rounded(8.0, theme::well()));
    container(column![art, bar(96.0, 10.0), bar(64.0, 8.0)].spacing(theme::S2)).padding(theme::S2).into()
}

/// A card: cover, name, second line. Click opens; releases also play on
/// double-click and can be dragged onto a playlist. `entry` is one the page
/// holds, or one made for the card.
fn card<'a>(app: &'a App, entry: impl Borrow<Entry> + 'a, name: String) -> Element<'a, Message> {
    let e = entry.borrow();
    let art: Element<'a, Message> = if e.kind == EntryKind::Artist {
        self::round(app, e.thumb(), CARD - 16.0)
    } else {
        cover(app, e.thumb(), CARD - 16.0, false, Icon::Disc3)
    };
    let body = column![
        art,
        one_line(name).size(theme::T_LABEL).font(SEMIBOLD),
        one_line(e.sub.clone()).size(theme::T_SMALL).color(theme::DIM),
    ]
    .spacing(theme::S1 + 2.0)
    .width(CARD - 16.0)
    .clip(true);
    let b = button(body).padding(theme::S2).width(CARD).style(theme::row_button(false)).on_press_maybe(e.page().map(Message::Go));
    let Some(payload) = e.payload() else { return grab(b).on_context(super::on_entry(entry)).into() };
    let area = mouse_area(b).on_double_click(Message::Lib(Lib::PlayCollection(e.kind, e.id.clone(), false)));
    grab(area).on_drag(move |p| Message::Lib(Lib::DragBegin(payload.clone(), p))).on_context(super::on_entry(entry)).into()
}

fn release_card<'a>(app: &'a App, r: &'a Release) -> Element<'a, Message> {
    card(app, r.entry(), r.name.clone())
}

fn artist_card<'a>(app: &'a App, e: &'a Entry, rank: usize) -> Element<'a, Message> {
    card(app, e, format!("{rank}. {}", e.name))
}

/// A section of cards: a row that fits the page, or all of them once opened.
fn shelf<'a>(head: Element<'a, Message>, more: Option<(bool, Message)>, cards: Vec<Element<'a, Message>>, open: bool) -> Element<'a, Message> {
    let mut top = row![head, Space::new().width(Length::Fill)].align_y(Alignment::Center);
    if let Some((open, message)) = more {
        top = top.push(text_button(if open { "Show less" } else { "Show all" }, message));
    }
    let cards: Element<'a, Message> = if open { row(cards).spacing(theme::S1).wrap().into() } else { row(cards).spacing(theme::S1).into() };
    column![container(top).padding(sides(theme::S2, theme::S2)), cards].spacing(theme::S2).into()
}

// --- Artist pages --------------------------------------------------------------

pub fn artist(app: &App, page: Page) -> Element<'_, Message> {
    let Some(a) = app.browse.artists.get(&page) else { return loading(true) };
    if a.loading {
        return loading(true);
    }
    if let Some(e) = &a.error {
        return failed(Icon::User, "This artist didn't load", e, page);
    }
    // The layout follows the panel's width (side panels make it narrower).
    let body = responsive(move |size| artist_body(app, page, a, size.width)).height(Length::Shrink);
    let list = scrollable(body).id(page.scroll_id()).on_scroll(move |v| m(Browse::Scrolled(page, v))).style(theme::scroll).auto_scroll(true).width(Length::Fill).height(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

fn artist_body<'a>(app: &'a App, page: Page, a: &'a ArtistPage, width: f32) -> Element<'a, Message> {
    let mut meta = Vec::new();
    if a.followers > 0 {
        meta.push(state::followers(a.followers));
    }
    if !a.genres.is_empty() {
        meta.push(a.genres.join(", "));
    }
    let mut info = column![text("ARTIST").size(theme::T_CAPTION).color(theme::DIM).font(SEMIBOLD), text(a.name.as_str()).size(ARTIST_NAME).font(BOLD)].spacing(theme::S1);
    if !meta.is_empty() {
        info = info.push(text(meta.join(" · ")).size(theme::T_BODY).color(theme::DIM));
    }
    let head = row![round(app, a.image.clone(), ARTIST_ART), info.width(Length::Fill)].spacing(theme::S5).align_y(Alignment::End);
    let playing = app.player.playing && app.context_is(page);
    let actions = row![
        play_button(playing, (!a.top.items.is_empty()).then_some(m(Browse::Play(page, false)))),
        icon_button(Icon::Shuffle, if a.shuffling { "Getting songs ready…" } else { "Shuffle play" }, m(Browse::Play(page, true)), a.shuffling),
        follow_button(page, a.following),
        icon_button(Icon::Link, "Copy link", Message::Lib(Lib::CopyLink(open_url_of(&a.uri))), false),
    ]
    .spacing(theme::S2)
    .align_y(Alignment::Center);

    let latest = a.latest.map(|i| &a.releases[i]);
    let side = width >= SIDE_BY_SIDE && latest.is_some();
    // The first section's headings are measured with the header: the rows
    // start right below them.
    let titles: Element<'a, Message> = if side {
        row![container(section_title("Popular")).width(Length::Fill), container(section_title("Latest release")).width(LATEST)].spacing(theme::S5).into()
    } else {
        section_title("Popular")
    };
    let measured = sensor(container(column![head, actions, titles].spacing(theme::S4)).padding(Padding { bottom: theme::S2, ..PAGE })).on_resize(move |s| m(Browse::Measured(page, s.height)));

    let mut col = column![measured];
    let popular = popular(app, page, a, !side);
    match latest {
        Some(r) if side => {
            let both = row![container(popular).width(Length::Fill), container(latest_card(app, r)).width(LATEST)].spacing(theme::S5);
            col = col.push(container(both).padding(sides(PAGE.left - theme::S2, PAGE.right)));
        }
        _ => {
            col = col.push(container(popular).padding(rows_pad()));
            if let Some(r) = latest {
                let section = column![section_title("Latest release"), container(latest_card(app, r)).max_width(420)].spacing(theme::S3);
                col = col.push(container(section).padding(Padding { top: theme::S5, ..sides(PAGE.left, PAGE.right) }));
            }
        }
    }
    col = col.push(container(discography(app, page, a, width)).padding(Padding { top: theme::S5, ..rows_pad() }));
    col.push(Space::new().height(PAGE.bottom + theme::S5)).into()
}

/// The ten most popular songs.
fn popular<'a>(app: &'a App, page: Page, a: &'a ArtistPage, wide_rows: bool) -> Element<'a, Message> {
    let list = &a.top;
    if list.loading && list.items.is_empty() {
        return skeleton_rows(POPULAR);
    }
    if list.items.is_empty() {
        let note = if list.error.is_some() { "Popular songs didn't load." } else { "Spotify has no popular songs for this artist yet." };
        return container(text(note).size(theme::T_BODY).color(theme::DIM)).padding([theme::S2, theme::S2]).into();
    }
    column(list.items.iter().enumerate().map(|(i, song)| tracklist::row(app, page, i, song, wide_rows))).into()
}

fn latest_card<'a>(app: &'a App, r: &'a Release) -> Element<'a, Message> {
    let kind = if r.tracks > 0 { format!("{} · {}", r.label, state::songs(r.tracks)) } else { r.label.to_string() };
    let info = column![
        text(r.name.as_str()).size(theme::T_HEADING).font(SEMIBOLD),
        text(state::release_date(&r.date)).size(theme::T_SMALL).color(theme::DIM),
        text(kind).size(theme::T_SMALL).color(theme::DIM),
    ]
    .spacing(2)
    .width(Length::Fill);
    let body = row![cover(app, r.thumb(), 96.0, false, Icon::Disc3), info].spacing(theme::S4).align_y(Alignment::Center);
    let b = button(container(body).padding(theme::S3).width(Length::Fill)).padding(0).width(Length::Fill).style(theme::well_button).on_press_maybe(r.page().map(Message::Go));
    grab(mouse_area(b).on_double_click(Message::Lib(Lib::PlayCollection(EntryKind::Album, r.id.clone(), false))))
        .on_drag(move |p| Message::Lib(Lib::DragBegin(Payload::Collection { kind: EntryKind::Album, id: r.id.clone(), name: r.name.clone() }, p)))
        .on_context(super::on_entry(r.entry()))
        .into()
}

/// Albums, singles and EPs, compilations and appearances: a row of cards
/// each, all of them after "Show all". Empty sections are left out.
fn discography<'a>(app: &'a App, page: Page, a: &'a ArtistPage, width: f32) -> Element<'a, Message> {
    let n = fit(width - PAGE.left - PAGE.right + theme::S2 * 2.0);
    if a.releases_loading {
        let cards = (0..n).map(|_| card_skeleton()).collect();
        return shelf(section_title("Discography"), None, cards, false);
    }
    // Never an empty space without a word.
    if a.groups.is_empty() {
        let note = a.releases_error.as_ref().map_or("Spotify has no albums or singles for this artist.".to_string(), |e| format!("The albums didn't load: {e}"));
        let again = button(text("Try again").size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::ghost).on_press(m(Browse::Retry(page)));
        let mut buttons = row![again].spacing(theme::S3).align_y(Alignment::Center);
        let mut body = column![section_title("Discography"), text(note).size(theme::T_BODY).color(theme::DIM)].spacing(theme::S3);
        // With Soloist, the connection that answers best has to be allowed once.
        if a.releases_error.is_some() && !app.auth.playback && !app.demo {
            body = body.push(text("Spotidwid's own connection to Spotify gets them more reliably. It has to be allowed once, in your browser.").size(theme::T_BODY).color(theme::DIM));
            let allow = button(text("Allow").size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::ghost);
            buttons = buttons.push(allow.on_press_maybe(app.may_sign_in(Kind::Playback).then_some(Message::SignIn(Kind::Playback))));
        }
        let body = body.push(buttons);
        return container(body).padding(sides(theme::S2, 0.0)).into();
    }
    column(a.groups.iter().map(|(group, list)| {
        let open = a.expanded.contains(group);
        let more = (list.len() > n).then(|| (open, m(Browse::ShowAll(page, *group))));
        let cards = list.iter().take(if open { GRID_MAX } else { n }).map(|&i| release_card(app, &a.releases[i])).collect();
        shelf(section_title(group.label()), more, cards, open)
    }))
    .spacing(theme::S5)
    .into()
}

// --- Podcast pages and Your Episodes ---------------------------------------

pub fn show(app: &App, page: Page) -> Element<'_, Message> {
    let Some(s) = app.browse.shows.get(&page) else { return loading(false) };
    if s.loading {
        return loading(false);
    }
    if let Some(e) = &s.error {
        return failed(Icon::Podcast, "This podcast didn't load", e, page);
    }
    let head = responsive(move |size| show_head(app, page, s, size.width)).height(Length::Shrink);
    episode_list(app, page, &s.episodes, Some(head.into()), false)
}

fn show_head<'a>(app: &'a App, page: Page, s: &'a ShowPage, width: f32) -> Element<'a, Message> {
    let mut info = column![text("PODCAST").size(theme::T_CAPTION).color(theme::DIM).font(SEMIBOLD), text(s.name.as_str()).size(theme::T_TITLE).font(BOLD)].spacing(theme::S1);
    if !s.description.is_empty() {
        // Roughly how many lines the description takes at this width.
        let per_line = ((width - SHOW_ART - theme::S5) / (theme::T_BODY * 0.52)).max(20.0);
        let long = s.description.chars().count() as f32 / per_line > ABOUT_LINES;
        let about = text(s.description.as_str()).size(theme::T_BODY).color(theme::DIM).line_height(LineHeight::Relative(1.4));
        info = info.push(if long && !s.about { Element::from(container(about).max_height(LINE * ABOUT_LINES).clip(true)) } else { about.into() });
        if long {
            info = info.push(text_button(if s.about { "Show less" } else { "Show more" }, m(Browse::About(page))));
        }
    }
    let mut meta = vec![s.publisher.clone()];
    if s.total > 0 {
        meta.push(state::episode_count(s.total));
    }
    info = info.push(text(meta.join(" · ")).size(theme::T_SMALL).color(theme::DIM));
    let header = row![cover(app, s.image.clone(), SHOW_ART, false, Icon::Podcast), info.width(Length::Fill)].spacing(theme::S5).align_y(Alignment::End);
    let playing = app.player.playing && app.context_is(page);
    let actions = row![
        play_button(playing, (!s.episodes.list.items.is_empty()).then_some(m(Browse::Play(page, false)))),
        follow_button(page, s.following),
        icon_button(Icon::Link, "Copy link", Message::Lib(Lib::CopyLink(open_url_of(&s.uri))), false),
    ]
    .spacing(theme::S2)
    .align_y(Alignment::Center);
    let order = s.episodes.order.unwrap_or(Order::Newest);
    let sort = super::choice::segmented(vec![("Newest", m(Browse::Order(page, Order::Newest))), ("Oldest", m(Browse::Order(page, Order::Oldest)))], usize::from(order == Order::Oldest));
    let toolbar = row![section_title("All episodes"), Space::new().width(Length::Fill), sort].align_y(Alignment::Center);
    column![header, actions, toolbar].spacing(theme::S4).into()
}

pub fn episodes(app: &App) -> Element<'_, Message> {
    let eps = &app.browse.saved;
    let count = eps.saved_count();
    let sub = if eps.list.loading {
        "Loading…".to_string()
    } else if eps.list.error.is_some() {
        "Saved episodes".to_string()
    } else {
        state::episode_count(count as u64)
    };
    let playing = app.player.playing && app.context_is(Page::Episodes);
    let info = column![
        column![
            text("PLAYLIST").size(theme::T_CAPTION).color(theme::DIM).font(SEMIBOLD),
            text("Your Episodes").size(theme::T_TITLE).font(BOLD),
            text(sub).size(theme::T_BODY).color(theme::DIM)
        ]
        .spacing(2),
        super::pages::play_pill(playing, (count > 0).then_some(m(Browse::Play(Page::Episodes, false)))),
    ]
    .spacing(theme::S3);
    let top = row![episodes_art(112.0), info].spacing(theme::S5).align_y(Alignment::End);
    column![container(top).padding(Padding { bottom: theme::S4, ..PAGE }), episode_list(app, Page::Episodes, eps, None, true)].into()
}

/// A virtualised list of episodes. `head` scrolls above the rows and is
/// measured, so the rows know where they start. `show_names` adds each
/// episode's podcast (Your Episodes).
pub fn episode_list<'a>(app: &'a App, page: Page, eps: &'a Episodes, head: Option<Element<'a, Message>>, show_names: bool) -> Element<'a, Message> {
    let list = &eps.list;
    let mut col: Vec<Element<'a, Message>> = Vec::new();
    if let Some(h) = head {
        col.push(sensor(container(h).padding(Padding { bottom: theme::S2, ..PAGE })).on_resize(move |s| m(Browse::Measured(page, s.height))).into());
    }
    if list.loading && list.items.is_empty() {
        col.push(episode_skeleton());
    } else if let Some(e) = &list.error {
        col.push(failed(Icon::Podcast, "Episodes didn't load", e, page));
    } else if list.items.is_empty() {
        col.push(if page == Page::Episodes {
            notice(Icon::Podcast, "No saved episodes yet", "Save an episode with the plus button on any podcast page and it shows up here.".into(), None)
        } else {
            notice(Icon::Podcast, "No episodes yet", "This podcast hasn't published anything yet.".into(), None)
        });
    } else {
        let range = list.window();
        let this_year = state::this_year();
        let mut rows: Vec<Element<'a, Message>> = Vec::with_capacity(range.len() + 2);
        rows.push(Space::new().height(range.start as f32 * EPISODE_ROW).into());
        for i in range.clone() {
            rows.push(episode_row(app, page, i, &list.items[i], &eps.info[i], show_names, this_year));
        }
        rows.push(Space::new().height((list.items.len() - range.end) as f32 * EPISODE_ROW).into());
        col.push(container(column(rows)).padding(rows_pad()).into());
    }
    col.push(Space::new().height(super::foot().max(theme::S5)).into());
    let list = scrollable(column(col)).id(page.scroll_id()).on_scroll(move |v| m(Browse::Scrolled(page, v))).style(theme::scroll).auto_scroll(true).width(Length::Fill).height(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

fn episode_skeleton<'a>() -> Element<'a, Message> {
    column((0..4).map(|i| {
        let art = container(Space::new()).width(EPISODE_ART).height(EPISODE_ART).style(theme::rounded(8.0, theme::well()));
        row![art, column![bar(220.0 + (i % 2) as f32 * 80.0, 12.0), bar(360.0, 10.0), bar(300.0, 10.0), bar(120.0, 10.0)].spacing(theme::S2)]
            .spacing(theme::S4)
            .align_y(Alignment::Center)
            .height(EPISODE_ROW)
            .into()
    }))
    .padding(sides(PAGE.left, PAGE.right))
    .into()
}

/// One episode: cover, title, the start of its description, then play,
/// date, length, how far you got, and save.
fn episode_row<'a>(app: &'a App, page: Page, index: usize, item: &'a Item, info: &'a EpisodeInfo, show_name: bool, this_year: i32) -> Element<'a, Message> {
    let list = app.list(page);
    let selected = list.is_some_and(|l| l.selected == Some(index));
    let hovered = list.is_some_and(|l| l.hovered == Some(index));
    let current = app.player.item.as_ref().is_some_and(|i| i.uri == item.uri);
    let playing = current && app.player.playing;

    let mut body = column![one_line(item.name.as_str()).size(theme::T_LABEL + 1.0).font(SEMIBOLD).color(if current { theme::accent() } else { theme::TEXT })]
        .spacing(theme::S1)
        .width(Length::Fill)
        .clip(true);
    let mut lines = 2.0;
    if let (true, Some(show)) = (show_name, &item.show) {
        body = body.push(tracklist::link(show.name.as_str(), Sid::new(&show.id).map(Page::Show)));
        lines = 1.0;
    }
    if !info.description.is_empty() {
        let about = text(info.description.as_str()).size(theme::T_BODY).color(theme::DIM).line_height(LineHeight::Relative(1.4));
        body = body.push(container(about).height(LINE * lines + 1.0).clip(true));
    }

    // The accent colour, which Clean keeps for what is playing.
    let fill = if current || theme::look() != crate::prefs::Look::Clean { theme::accent() } else { theme::TEXT };
    let play = button(container(icon_filled(if playing { Icon::Pause } else { Icon::Play }, 12.0, theme::on(fill))).center(28))
        .padding(0)
        .style(move |_, st| {
            let mut s = theme::pill(fill)(&iced::Theme::Dark, st);
            s.border.radius = theme::round(14.0).into();
            s.shadow = Shadow::default();
            s
        })
        .on_press(if current { Message::Transport(Transport::Toggle) } else { Message::PlayRow(page, index) });
    let mut foot = row![tip_for(play, if playing { "Pause" } else { "Play" })].spacing(theme::S3).align_y(Alignment::Center);
    if item.explicit {
        foot = foot.push(tracklist::explicit());
    }
    let when = state::episode_date(&info.date, this_year);
    let length = long_duration(item.duration_ms as u64);
    foot = foot.push(one_line(if when.is_empty() { length } else { format!("{when} · {length}") }).size(theme::T_SMALL).color(theme::DIM));
    if info.played {
        foot = foot.push(row![icon(Icon::CircleCheck, 14.0, theme::accent()), text("Played").size(theme::T_SMALL).color(theme::accent()).font(SEMIBOLD)].spacing(theme::S1).align_y(Alignment::Center));
    } else if let Some(p) = info.progress(item.duration_ms) {
        foot = foot.push(progress(p));
        foot = foot.push(one_line(state::time_left(item.duration_ms, info.resume_ms)).size(theme::T_SMALL).color(theme::DIM));
    }
    foot = foot.push(Space::new().width(Length::Fill));
    let saved = info.saved.unwrap_or(page == Page::Episodes);
    foot = foot.push(save_button(page, index, saved));
    body = body.push(foot);

    let content = row![cover(app, item.image.clone(), EPISODE_ART, false, Icon::Podcast), body].spacing(theme::S4).align_y(Alignment::Center);
    let bg = if selected { Some(theme::active()) } else if hovered { Some(theme::hover()) } else { None };
    let boxed = container(content).padding([0.0, theme::S2]).height(EPISODE_ROW).width(Length::Fill).align_y(Alignment::Center).style(move |_| container::Style {
        background: bg.map(Background::Color),
        border: Border { radius: theme::radius_row().into(), ..Border::default() },
        ..container::Style::default()
    });
    let area = mouse_area(boxed)
        .on_press(Message::SelectRow(page, index))
        .on_double_click(Message::PlayRow(page, index))
        .on_enter(Message::HoverRow(page, Some(index)))
        .on_exit(Message::HoverRow(page, None));
    grab(area)
        .on_drag(move |p| Message::Lib(Lib::DragBegin(Payload::Tracks { uris: vec![item.uri.clone()], label: item.name.clone(), from: Some((page, index)) }, p)))
        .on_context(move |p| Mnu::Open(On::Row(page, index), p).into())
        .into()
}

/// How far into an episode you got: in the accent colour, quietly white in
/// Clean (like the play buttons).
fn progress<'a>(p: f32) -> Element<'a, Message> {
    const W: f32 = 64.0;
    let fill = if theme::look() == crate::prefs::Look::Clean { theme::TEXT } else { theme::accent() };
    let done = container(Space::new()).width(W * p).height(4).style(theme::rounded(2.0, fill));
    container(done).width(W).height(4).style(theme::rounded(2.0, theme::active())).into()
}

/// Save to (or remove from) Your Episodes.
fn save_button<'a>(page: Page, index: usize, saved: bool) -> Element<'a, Message> {
    let (i, color, tip) = if saved { (Icon::CircleCheck, theme::accent(), "Remove from Your Episodes") } else { (Icon::Plus, theme::DIM, "Save to Your Episodes") };
    let b = super::plain_button(icon(i, theme::ICON_PLAYER, color), 32).on_press(m(Browse::SaveEpisode(page, index)));
    // Each row's hover bead needs its own key.
    tip_for(bead(&format!("episode-save-{}-{index}", page.key()), 16.0, false, b), tip)
}

// --- Your top music ------------------------------------------------------------

pub fn top(app: &App) -> Element<'_, Message> {
    let body = responsive(move |size| top_body(app, size.width)).height(Length::Shrink);
    let list = scrollable(body).id(Page::Top.scroll_id()).on_scroll(|v| m(Browse::Scrolled(Page::Top, v))).style(theme::scroll).auto_scroll(true).width(Length::Fill).height(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

fn top_body(app: &App, width: f32) -> Element<'_, Message> {
    let t = &app.browse.top;
    let r = t.current();
    let label = t.range.label();
    let playing = app.player.playing && app.context_is(Page::Top);
    let title_row = row![title("Your top music"), Space::new().width(Length::Fill), play_button(playing, (!r.songs.is_empty()).then_some(m(Browse::Play(Page::Top, false))))].align_y(Alignment::Center);
    let mut head = column![
        container(column![title_row, chips(&Range::ALL, t.range, Range::label, |r| m(Browse::Range(r)))].spacing(theme::S3)).padding(sides(PAGE.left, PAGE.right))
    ]
    .spacing(theme::S5);
    let has_songs = !r.songs.is_empty() && r.error.is_none();
    if r.loading && r.songs.is_empty() && r.artists.is_empty() {
        head = head.push(container(skeleton_rows(6)).padding(rows_pad()));
    } else if let Some(e) = &r.error {
        head = head.push(failed(Icon::ChartColumn, "Your top music didn't load", e, Page::Top));
    } else if r.songs.is_empty() && r.artists.is_empty() {
        head = head.push(notice(Icon::ChartColumn, "Not enough listening yet", "Spotify needs more listening history for this period. Try a longer one.".into(), None));
    } else {
        if !r.artists.is_empty() {
            let n = fit(width - PAGE.left - PAGE.right + theme::S2 * 2.0);
            let more = (r.artists.len() > n).then(|| (t.all_artists, m(Browse::AllArtists)));
            let cards = r.artists.iter().enumerate().take(if t.all_artists { GRID_MAX } else { n }).map(|(i, e)| artist_card(app, e, i + 1)).collect();
            head = head.push(container(shelf(section_title(format!("Top artists · {label}")), more, cards, t.all_artists)).padding(rows_pad()));
        }
        if has_songs {
            head = head.push(container(section_title(format!("Top songs · {label}"))).padding(sides(PAGE.left, PAGE.right)));
        }
    }
    let measured = sensor(container(head).padding(Padding { top: PAGE.top, right: 0.0, bottom: theme::S2, left: 0.0 })).on_resize(|s| m(Browse::Measured(Page::Top, s.height)));
    let mut col = column![measured];
    if has_songs {
        let list = &t.list;
        let range = list.window();
        let mut rows: Vec<Element<'_, Message>> = Vec::with_capacity(range.len() + 2);
        rows.push(Space::new().height(range.start as f32 * crate::app::ROW_HEIGHT).into());
        for i in range.clone() {
            rows.push(tracklist::row(app, Page::Top, i, &list.items[i], true));
        }
        rows.push(Space::new().height((list.items.len() - range.end) as f32 * crate::app::ROW_HEIGHT).into());
        col = col.push(container(column(rows)).padding(rows_pad()));
    }
    col.push(Space::new().height(PAGE.bottom + theme::S5)).into()
}

// --- Home ------------------------------------------------------------------------

/// Home: `head`, then Spotify's shelves for you, then what you played recently.
pub fn home<'a>(app: &'a App, head: Element<'a, Message>) -> Element<'a, Message> {
    let measured = sensor(column![head, responsive(move |size| home_shelves(app, size.width)).height(Length::Shrink)]).on_resize(|s| m(Browse::Measured(Page::Home, s.height)));
    let mut col = column![measured].width(Length::Fill);
    let list = &app.home;
    if list.loading && list.items.is_empty() {
        col = col.push(container(skeleton_rows(6)).padding(rows_pad()));
    } else if let Some(e) = &list.error {
        col = col.push(container(text(format!("What you played didn't load: {e}")).size(theme::T_BODY).color(theme::DIM)).padding(sides(PAGE.left, PAGE.right)));
    } else {
        let range = list.window();
        let mut rows: Vec<Element<'_, Message>> = Vec::with_capacity(range.len() + 2);
        rows.push(Space::new().height(range.start as f32 * crate::app::ROW_HEIGHT).into());
        rows.extend(range.clone().map(|i| tracklist::row(app, Page::Home, i, &list.items[i], true)));
        rows.push(Space::new().height((list.items.len() - range.end) as f32 * crate::app::ROW_HEIGHT).into());
        col = col.push(container(column(rows)).padding(rows_pad()));
    }
    let list = scrollable(col.push(Space::new().height(super::foot()))).id(Page::Home.scroll_id()).on_scroll(|v| m(Browse::Scrolled(Page::Home, v)));
    crate::ui::bounce::bounce(list.style(theme::scroll).auto_scroll(true).width(Length::Fill).height(Length::Fill), app.motion_on()).into()
}

fn home_shelves(app: &App, width: f32) -> Element<'_, Message> {
    let s = &app.browse.shelves;
    let n = fit(width - PAGE.left - PAGE.right + theme::S2 * 2.0);
    let mut col = column![].spacing(theme::S5);
    if s.list.is_empty() {
        if s.loading {
            col = col.push(shelf(section_title("Made for you"), None, (0..n).map(|_| card_skeleton()).collect(), false));
        } else if !app.auth.playback && !app.demo {
            let allow = button(text("Allow").size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::ghost);
            let words = text("Your mixes and what Spotify makes for you come over Spotidwid's own connection. It has to be allowed once, in your browser.").size(theme::T_BODY).color(theme::DIM);
            let allow = allow.on_press_maybe(app.may_sign_in(Kind::Playback).then_some(Message::SignIn(Kind::Playback)));
            col = col.push(container(column![section_title("Made for you"), words, allow].spacing(theme::S3)).padding(sides(theme::S2, 0.0)));
        } else if let Some(e) = &s.error {
            let again = button(text("Try again").size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::ghost).on_press(m(Browse::Retry(Page::Home)));
            let words = text(format!("Your mixes didn't load: {e}")).size(theme::T_BODY).color(theme::DIM);
            col = col.push(container(column![section_title("Made for you"), words, again].spacing(theme::S3)).padding(sides(theme::S2, 0.0)));
        }
    }
    for (i, part) in s.list.iter().enumerate() {
        let more = (part.cards.len() > n).then(|| (part.open, m(Browse::AllOf(i))));
        let cards = part.cards.iter().take(if part.open { GRID_MAX } else { n }).map(|e| card(app, e, e.name.clone())).collect();
        col = col.push(shelf(section_title(part.name), more, cards, part.open));
    }
    if !app.home.items.is_empty() || app.home.loading || app.home.error.is_some() {
        col = col.push(container(section_title("Recently played")).padding(sides(theme::S2, 0.0)));
    }
    container(col).padding(Padding { bottom: theme::S2, ..rows_pad() }).into()
}

// --- Ways in ---------------------------------------------------------------------

/// Art for Your top music and Your Episodes: the accent colour, deepening.
fn art<'a>(i: Icon, size: f32, angle: f32) -> Element<'a, Message> {
    let radius = if size > 100.0 { theme::radius_sm() } else { 4.0 };
    let a = theme::accent();
    let deep = Color { r: a.r * 0.35, g: a.g * 0.35, b: a.b * 0.35, a: 1.0 };
    container(icon(i, (size * 0.42).round(), Color::WHITE))
        .center(size)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(gradient::Linear::new(Radians(angle)).add_stop(0.0, deep).add_stop(1.0, a).into())),
            border: Border { radius: theme::round(radius).into(), ..Border::default() },
            ..container::Style::default()
        })
        .into()
}

pub fn top_art<'a>(size: f32) -> Element<'a, Message> {
    art(Icon::ChartColumn, size, 2.4)
}

pub fn episodes_art<'a>(size: f32) -> Element<'a, Message> {
    art(Icon::Podcast, size, 0.8)
}

/// Shortcuts to Liked Songs, Your top music and Your Episodes, under Home's
/// greeting. In a narrow window they are their pictures alone.
pub fn home_tiles<'a>() -> Element<'a, Message> {
    responsive(|size| {
        let width = (size.width - 2.0 * theme::S2) / 3.0;
        // Room for the longest name beside a picture this large, in type this large.
        let (size, gap, type_size) = if width >= 180.0 { (40.0, theme::S3, theme::T_LABEL) } else { (32.0, theme::S2, theme::T_BODY) };
        let tile = |art: fn(f32) -> Element<'static, Message>, label: &'static str, to: Page| -> Element<'static, Message> {
            let named = width >= 128.0;
            let content = if named {
                container(row![art(size), one_line(label).size(type_size).font(SEMIBOLD)].spacing(gap).align_y(Alignment::Center)).center_y(Length::Fill)
            } else {
                container(art(40.0)).center(Length::Fill)
            };
            let tile = button(content).padding(theme::S2).width(Length::Fill).height(TILE).style(theme::well_button).on_press(Message::Go(to));
            if named { tile.into() } else { super::tip_for(tile, label) }
        };
        row![
            tile(liked_art, "Liked Songs", Page::Liked),
            tile(top_art, "Your top music", Page::Top),
            tile(episodes_art, "Your Episodes", Page::Episodes),
        ]
        .spacing(theme::S2)
        .into()
    })
    .height(TILE)
    .into()
}

/// Your Episodes, at the top of Your Library's podcasts.
pub fn episodes_row(app: &App) -> Element<'_, Message> {
    let saved = &app.browse.saved;
    let sub = if app.browse.saved_loaded && !saved.list.loading && saved.list.error.is_none() {
        format!("Playlist · {}", state::episode_count(saved.saved_count() as u64))
    } else {
        "Playlist · Saved episodes".into()
    };
    let content = row![episodes_art(40.0), column![text("Your Episodes").size(theme::T_LABEL).font(SEMIBOLD), text(sub).size(theme::T_SMALL).color(theme::DIM)].spacing(1)]
        .spacing(theme::S3)
        .align_y(Alignment::Center);
    button(container(content).height(ENTRY_HEIGHT).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding([0.0, theme::S2])
        .style(theme::row_button(false))
        .on_press(Message::Go(Page::Episodes))
        .into()
}
