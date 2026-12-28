//! A virtualised list of songs: only the rows on screen (plus a few) are
//! built; spacers stand in for the rest. Click selects, double-click or
//! Enter plays, arrow keys move the selection.
use super::{icon, time, SEMIBOLD};
use crate::app::library::{Lib, Payload, Target};
use crate::app::menu::{Mnu, On};
use crate::app::{App, Message, Page, Sid, TrackList, ROW_HEIGHT};
use crate::ui::grab::grab;
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::{button, column, container, image, mouse_area, scrollable, stack, text, Space};
use iced::{Alignment, Background, Border, Element, Length};

/// Cover thumbnails in rows (Spotify-like density).
const THUMB: f32 = 36.0;
/// The "E" after an explicit song's name, with the gap before it.
const BADGE: f32 = 21.0;

pub fn list<'a>(app: &'a App, page: Page, list: &'a TrackList) -> Element<'a, Message> {
    if list.loading && list.items.is_empty() {
        return skeleton();
    }
    if let Some(e) = &list.error {
        return container(text(format!("Couldn't load this: {e}")).color(theme::dim())).padding(24).into();
    }
    let range = list.window();
    let mut rows = Vec::with_capacity(range.len() + 2);
    rows.push(Space::new().height(range.start as f32 * ROW_HEIGHT).into());
    for index in range.clone() {
        rows.push(row(app, page, index, &list.items[index], true));
    }
    rows.push(Space::new().height((list.items.len() - range.end) as f32 * ROW_HEIGHT).into());
    if let Some(more) = app.suggestions(page) {
        rows.push(super::library::suggestions(app, page, more, range.end == list.items.len()));
    }
    rows.push(Space::new().height(super::foot()).into());
    // When the songs replace the grey placeholder rows, they rise in one by one.
    let list = scrollable(crate::ui::stagger::stagger(rows, app.motion_on()).padding([0.0, theme::S2]))
        .id(page.scroll_id())
        .on_scroll(move |v| Message::Scrolled(page, v))
        .style(theme::scroll).auto_scroll(true)
        .height(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).into()
}

/// One song row. `wide` adds the album column (off in the narrow song list
/// of search results, and on album pages, where every row is the same album).
pub fn row<'a>(app: &'a App, page: Page, index: usize, item: &'a spotidwid_core::queue::Item, wide: bool) -> Element<'a, Message> {
    let list = app.list(page);
    let selected = list.is_some_and(|l| l.selected == Some(index));
    let hovered = list.is_some_and(|l| l.hovered == Some(index));
    let playing = app.player.item.as_ref().is_some_and(|i| i.uri == item.uri);
    let show_album = wide && !matches!(page, Page::Album(_));
    let accent = if playing { theme::accent() } else { theme::text() };
    let number: Element<'a, Message> = if hovered {
        // One click plays the song (or pauses and resumes the one playing), as in Spotify.
        let (glyph, press) = if playing {
            (if app.player.playing { Icon::Pause } else { Icon::Play }, Message::PlayPress)
        } else {
            (Icon::Play, Message::PlayRow(page, index))
        };
        button(super::icon_filled(glyph, theme::ICON_ROW - 2.0, if playing { theme::accent() } else { theme::text() }))
            .padding(4)
            .style(|_, st| button::Style {
                background: matches!(st, button::Status::Hovered | button::Status::Pressed).then_some(Background::Color(theme::hover())),
                border: Border { radius: theme::round(12.0).into(), ..Border::default() },
                ..button::Style::default()
            })
            .on_press(press)
            .into()
    } else if playing && app.player.playing {
        icon(Icon::AudioLines, theme::ICON_ROW, theme::accent())
    } else {
        text(index + 1).size(theme::T_BODY).color(if playing { theme::accent() } else { theme::faint() }).into()
    };
    let thumb: Element<'a, Message> = match app.covers.thumb(item.image.as_deref()) {
        Some(h) => image(h).width(THUMB).height(THUMB).border_radius(theme::round(4.0)).into(),
        None => container(Space::new()).width(THUMB).height(THUMB).style(theme::rounded(4.0, theme::well())).into(),
    };
    // Artist names (or the podcast) open their page.
    let mut artists = iced::widget::row![];
    match &item.show {
        Some(show) => artists = artists.push(link(show.name.as_str(), Sid::new(&show.id).map(Page::Show))),
        None => {
            for (i, a) in item.artists.iter().enumerate() {
                if i > 0 {
                    artists = artists.push(one_line(", ").size(theme::T_SMALL).color(theme::dim()));
                }
                artists = artists.push(link(a.name.as_str(), Sid::new(&a.id).map(Page::Artist)));
            }
        }
    }
    let mut title_row = iced::widget::row![one_line(item.name.as_str()).size(theme::T_LABEL).color(accent).font(SEMIBOLD).spare(if item.explicit { BADGE } else { 0.0 })].spacing(theme::S2 - 2.0).align_y(Alignment::Center);
    if item.explicit {
        title_row = title_row.push(explicit());
    }
    let mut content = iced::widget::row![
        container(number).width(24).align_x(Alignment::Center),
        thumb,
        column![title_row, artists].spacing(1).width(Length::FillPortion(5)).clip(true),
    ]
    .spacing(theme::S3)
    .align_y(Alignment::Center);
    if show_album {
        // The album opens its page, as in Spotify.
        let album: Element<'a, Message> = match &item.album {
            Some(a) => link_sized(a.name.as_str(), Sid::new(&a.id).map(Page::Album), theme::T_BODY),
            None => Space::new().into(),
        };
        content = content.push(container(album).width(Length::FillPortion(3)).clip(true));
    }
    // Spotify's add button: a plus on the hovered row, a tick on saved songs.
    content = content.push(super::save_in::row_button(app, item, hovered || selected));
    content = content.push(text(time(item.duration_ms)).size(theme::T_BODY).color(theme::dim()).width(44));
    let bg = if selected { Some(theme::active()) } else if hovered { Some(theme::hover()) } else { None };
    let body = container(content).padding([0.0, theme::S2]).height(ROW_HEIGHT).width(Length::Fill).align_y(Alignment::Center).style(move |_| container::Style {
        background: bg.map(Background::Color),
        border: Border { radius: theme::radius_row().into(), ..Border::default() },
        ..container::Style::default()
    });
    // While dragging over a playlist, a line shows where the song will land: above a row, or
    // below the last one.
    let target = app.drag.as_ref().and_then(|d| d.target.as_ref());
    let last = list.is_some_and(|l| index + 1 == l.items.len());
    let body: Element<'a, Message> = if target == Some(&Target::Row(page, index)) {
        stack![body, column![super::drop_line()]].into()
    } else if last && target == Some(&Target::Row(page, index + 1)) {
        stack![body, column![Space::new().height(Length::Fill), super::drop_line()]].into()
    } else {
        body.into()
    };
    let mut area = mouse_area(body)
        .on_press(Message::SelectRow(page, index))
        .on_double_click(Message::PlayRow(page, index))
        .on_enter(Message::HoverRow(page, Some(index)))
        .on_exit(Message::LeaveRow(page, index));
    if app.drag.is_some() {
        // The drop lands in the gap nearest the pointer, so a song goes where it is held.
        area = area.on_move(move |at| Message::DragOverRow(page, index, at.y > ROW_HEIGHT / 2.0));
    }
    grab(area)
        .on_drag(move |p| Message::Lib(Lib::DragBegin(Payload::Tracks { uris: vec![item.uri.clone()], label: item.name.clone(), from: Some((page, index)) }, p)))
        .on_context(move |p| Mnu::Open(On::Row(page, index), p).into())
        .into()
}

/// The "E" of an explicit song or episode.
pub fn explicit<'a>() -> Element<'a, Message> {
    container(text("E").size(9).color(theme::on(theme::text()))).padding([1, 4]).style(theme::rounded(3.0, theme::dim())).into()
}

/// A name that opens its page (an artist or a podcast): dim, brighter on hover.
pub fn link<'a>(name: &'a str, page: Option<Page>) -> Element<'a, Message> {
    link_sized(name, page, theme::T_SMALL)
}

/// [`link`] at another text size.
pub fn link_sized<'a>(name: &'a str, page: Option<Page>, size: f32) -> Element<'a, Message> {
    let label = one_line(name).size(size);
    match page {
        Some(p) => button(label)
            .padding(0)
            .style(|_, st| button::Style {
                text_color: if matches!(st, button::Status::Hovered | button::Status::Pressed) { theme::text() } else { theme::dim() },
                ..button::Style::default()
            })
            .on_press(Message::Go(p))
            .into(),
        None => label.color(theme::dim()).into(),
    }
}

/// Grey placeholders while a list loads.
pub fn skeleton<'a>() -> Element<'a, Message> {
    let bar = |w: f32| container(Space::new()).width(w).height(10).style(theme::rounded(5.0, theme::wash(0.07)));
    column((0..8).map(|i| {
        iced::widget::row![
            container(Space::new()).width(THUMB).height(THUMB).style(theme::rounded(4.0, theme::well())),
            column![bar(180.0 + (i % 3) as f32 * 40.0), bar(110.0)].spacing(8)
        ]
        .spacing(theme::S3)
        .align_y(Alignment::Center)
        .height(ROW_HEIGHT)
        .into()
    }))
    .padding([0.0, theme::S5 + theme::S1])
    .into()
}
