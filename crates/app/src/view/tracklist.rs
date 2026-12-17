//! A virtualised list of songs: only the rows on screen (plus a few) are
//! built; spacers stand in for the rest. Click selects, double-click or
//! Enter plays, arrow keys move the selection.
use super::{icon, time, SEMIBOLD};
use crate::app::{App, Message, Page, TrackList, ROW_HEIGHT};
use crate::ui::icons::Icon;
use crate::ui::theme;
use iced::widget::{column, container, image, mouse_area, row, scrollable, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};

pub fn list<'a>(app: &'a App, page: Page, list: &'a TrackList) -> Element<'a, Message> {
    if list.loading && list.items.is_empty() {
        return skeleton();
    }
    if let Some(e) = &list.error {
        return container(text(format!("Couldn't load this: {e}")).color(theme::DIM)).padding(24).into();
    }
    let range = list.window();
    let playing_uri = app.player.item.as_ref().map(|i| i.uri.as_str());
    let mut rows = Vec::with_capacity(range.len() + 2);
    rows.push(Space::new().height(range.start as f32 * ROW_HEIGHT).into());
    for index in range.clone() {
        let item = &list.items[index];
        let selected = list.selected == Some(index);
        let hovered = list.hovered == Some(index);
        let playing = playing_uri == Some(item.uri.as_str());
        rows.push(track_row(app, page, index, item, selected, hovered, playing));
    }
    rows.push(Space::new().height((list.items.len() - range.end) as f32 * ROW_HEIGHT).into());
    scrollable(column(rows).padding([0, 12]))
        .id(page.scroll_id())
        .on_scroll(move |v| Message::Scrolled(page, v))
        .style(theme::scroll)
        .height(Length::Fill)
        .into()
}

fn track_row<'a>(
    app: &'a App,
    page: Page,
    index: usize,
    item: &'a spotidwid_core::queue::Item,
    selected: bool,
    hovered: bool,
    playing: bool,
) -> Element<'a, Message> {
    let accent = if playing { theme::ROSE } else { theme::TEXT };
    let number: Element<'a, Message> = if playing && app.player.playing {
        icon(Icon::AudioLines, 16.0, theme::ROSE)
    } else if hovered {
        icon(Icon::Play, 15.0, theme::TEXT)
    } else {
        text(index + 1).size(13).color(theme::FAINT).into()
    };
    let thumb: Element<'a, Message> = match item.image.as_deref().map(|u| spotidwid_core::web::thumb(u, 64)).and_then(|u| app.covers.get(&u).cloned()) {
        Some(h) => image(h).width(40).height(40).border_radius(6).into(),
        None => container(Space::new()).width(40).height(40).style(theme::rounded(6.0, Color::from_rgba(1.0, 1.0, 1.0, 0.06))).into(),
    };
    let artists = match &item.show {
        Some(show) => show.name.clone(),
        None => item.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "),
    };
    let mut title_row = row![text(item.name.as_str()).size(14).color(accent).font(SEMIBOLD).wrapping(text::Wrapping::None)].spacing(6).align_y(Alignment::Center);
    if item.explicit {
        title_row = title_row.push(container(text("E").size(9).color(Color::BLACK)).padding([1, 4]).style(theme::rounded(3.0, theme::DIM)));
    }
    let content = row![
        container(number).width(28).align_x(Alignment::Center),
        thumb,
        column![title_row, text(artists).size(12).color(theme::DIM).wrapping(text::Wrapping::None)].spacing(2).width(Length::FillPortion(5)).clip(true),
        text(item.album.as_ref().map(|a| a.name.as_str()).unwrap_or("")).size(13).color(theme::DIM).wrapping(text::Wrapping::None).width(Length::FillPortion(3)),
        text(time(item.duration_ms)).size(13).color(theme::DIM).width(48),
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    let bg = if selected { Some(theme::ACTIVE) } else if hovered { Some(theme::HOVER) } else { None };
    let body = container(content).padding([0, 8]).height(ROW_HEIGHT).width(Length::Fill).align_y(Alignment::Center).style(move |_| container::Style {
        background: bg.map(Background::Color),
        border: Border { radius: 10.0.into(), ..Border::default() },
        ..container::Style::default()
    });
    mouse_area(body)
        .on_press(Message::SelectRow(page, index))
        .on_double_click(Message::PlayRow(page, index))
        .on_enter(Message::HoverRow(page, Some(index)))
        .on_exit(Message::HoverRow(page, None))
        .into()
}

/// Grey placeholders while a list loads.
fn skeleton<'a>() -> Element<'a, Message> {
    let bar = |w: f32| container(Space::new()).width(w).height(10).style(theme::rounded(5.0, Color::from_rgba(1.0, 1.0, 1.0, 0.07)));
    column((0..8).map(|i| {
        row![
            container(Space::new()).width(40).height(40).style(theme::rounded(6.0, Color::from_rgba(1.0, 1.0, 1.0, 0.06))),
            column![bar(180.0 + (i % 3) as f32 * 40.0), bar(110.0)].spacing(8)
        ]
        .spacing(14)
        .align_y(Alignment::Center)
        .height(ROW_HEIGHT)
        .into()
    }))
    .padding([0, 28])
    .into()
}
