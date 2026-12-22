//! The add button on songs and the "Save in" picker, as in Spotify today
//! (the logic is in app/saving.rs).
use super::{icon, icon_filled, tip_for, SEMIBOLD};
use crate::app::saving::Save;
use crate::app::{App, Message};
use crate::ui::grab::grab;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use iced::widget::{button, column, container, mouse_area, row, scrollable, stack, svg, text, text_input, Space};
use iced::{Alignment, Background, Color, Element, Length, Padding};
use spotidwid_core::queue::Item;

fn m(s: Save) -> Message {
    Message::Save(s)
}

/// The add button's square in a song row.
const SLOT: f32 = 28.0;
const PICKER_W: f32 = 304.0;
const PICKER_ROW: f32 = 44.0;
/// Rows shown in the picker before it scrolls.
const PICKER_ROWS: usize = 6;

/// A saved song's tick: a filled circle in `color` with a check cut out of it.
pub fn tick<'a>(size: f32, color: Color) -> Element<'a, Message> {
    let check = (size * 0.6).round();
    let mark = theme::on(color);
    stack![
        icon_filled(Icon::Circle, size, color),
        container(svg(icons::handle(Icon::Check, false, 34)).width(check).height(check).style(move |_, _| svg::Style { color: Some(mark) })).center(size),
    ]
    .width(size)
    .height(size)
    .into()
}

/// The add button in a song row: a plus while the pointer is on the row, a
/// tick for a song in Liked Songs, which opens the picker.
pub fn row_button<'a>(app: &App, item: &'a Item, hovered: bool) -> Element<'a, Message> {
    if !item.uri.starts_with("spotify:track:") {
        return Space::new().width(SLOT).into();
    }
    let saved = app.is_liked(&item.uri) == Some(true);
    if !saved && !hovered {
        return Space::new().width(SLOT).into();
    }
    let glyph = if saved { tick(16.0, theme::accent()) } else { icon(Icon::CirclePlus, 16.0, theme::DIM) };
    let song = item.clone();
    let tap = grab(container(glyph).center(SLOT)).on_tap(move |at| m(Save::Button(song.clone(), at)));
    // No tooltip while the picker is open: it would sit on top of the card.
    if app.saving.picker.is_some() {
        return tap.into();
    }
    tip_for(tap, if saved { "Add to playlist" } else { "Save to Liked Songs" })
}

/// The add button for the song playing (the player bar and Now Playing).
pub fn current_button(app: &App, size: f32, color: Color) -> Element<'_, Message> {
    let Some(item) = app.player.item.as_ref() else { return Space::new().width(32).into() };
    let saved = app.liked_now();
    let s = (size * app.motion.heart.value.clamp(0.3, 1.6)).round();
    let glyph = if saved { tick(s, color) } else { icon(Icon::CirclePlus, s, theme::DIM) };
    let tap = grab(container(glyph).center(32)).on_tap(|at| m(Save::Current(at)));
    let tip = if saved || !item.uri.starts_with("spotify:track:") { "Add to playlist" } else { "Save to Liked Songs" };
    let button = super::bead("save", 16.0, false, tap);
    if app.saving.picker.is_some() {
        return button;
    }
    tip_for(button, tip)
}

/// A tick box in the picker: a spinner while the playlist's songs are read.
fn tick_box<'a>(on: bool, reading: bool) -> Element<'a, Message> {
    if reading {
        icon(Icon::LoaderCircle, 18.0, theme::FAINT)
    } else if on {
        tick(18.0, theme::accent())
    } else {
        icon(Icon::Circle, 18.0, theme::DIM)
    }
}

fn picker_row<'a>(art: Element<'a, Message>, name: &'a str, sub: Option<String>, tick: Element<'a, Message>, on_press: Option<Message>) -> Element<'a, Message> {
    let mut label = column![text(name).size(theme::T_BODY).wrapping(text::Wrapping::None)].spacing(1).width(Length::Fill).clip(true);
    if let Some(sub) = sub {
        label = label.push(text(sub).size(theme::T_CAPTION).color(theme::DIM).wrapping(text::Wrapping::None));
    }
    button(row![art, label, tick].spacing(theme::S3).align_y(Alignment::Center).height(PICKER_ROW))
        .width(Length::Fill)
        .padding([0.0, theme::S2])
        .style(theme::row_button(false))
        .on_press_maybe(on_press)
        .into()
}

/// The Save in picker: Liked Songs and your playlists, ticked where the song
/// is, a search, New playlist, and Cancel or Done.
pub fn picker(app: &App) -> Option<Element<'_, Message>> {
    let p = app.saving.picker.as_ref()?;
    let filter = p.filter.trim().to_lowercase();
    let wanted = |name: &str| filter.is_empty() || name.to_lowercase().contains(&filter);

    let close = button(container(icon(Icon::X, 14.0, theme::DIM)).center(24)).padding(0).style(theme::row_button(false)).on_press(m(Save::Close));
    let what = match p.items.as_slice() {
        [one] => one.name.clone(),
        many => format!("{} songs", many.len()),
    };
    let head = row![
        column![text("Save in").size(theme::T_LABEL).font(SEMIBOLD), text(what).size(theme::T_SMALL).color(theme::DIM).wrapping(text::Wrapping::None)]
            .spacing(1)
            .width(Length::Fill)
            .clip(true),
        close
    ]
    .align_y(Alignment::Center);
    let search = text_input("Find playlist", &p.filter)
        .on_input(|s| m(Save::Filter(s)))
        .on_submit(m(Save::Done))
        .padding([6.0, theme::S3])
        .size(theme::T_BODY)
        .style(theme::input);
    let new = button(
        row![
            container(icon(Icon::Plus, theme::ICON_ROW, theme::TEXT)).center(32).style(theme::rounded(4.0, theme::well())),
            text(if p.creating { "Creating…" } else { "New playlist" }).size(theme::T_BODY)
        ]
        .spacing(theme::S3)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([theme::S1, theme::S2])
    .style(theme::row_button(false))
    .on_press_maybe((!p.creating).then(|| m(Save::New)));

    let mut rows: Vec<Element<'_, Message>> = Vec::new();
    if p.can_like() && wanted("Liked Songs") {
        let count = app.liked_count();
        let sub = Some(if count == 1 { "1 song".to_string() } else { format!("{count} songs") });
        rows.push(picker_row(super::library::liked_art(32.0), "Liked Songs", sub, tick_box(p.liked, false), Some(m(Save::ToggleLiked))));
    }
    for e in app.editable_playlists().filter(|e| wanted(&e.name)) {
        let art: Element<'_, Message> = match e.thumb().and_then(|u| app.covers.get(&u).cloned()) {
            Some(h) => iced::widget::image(h).width(32).height(32).border_radius(4).into(),
            None => container(icon(Icon::ListMusic, 14.0, theme::FAINT)).center(32).style(theme::rounded(4.0, theme::well())).into(),
        };
        let reading = p.reading.contains(&e.id);
        let on = p.chosen.contains(&e.id);
        rows.push(picker_row(art, e.name.as_str(), None, tick_box(on, reading), (!reading).then(|| m(Save::Toggle(e.id.clone())))));
    }
    let shown = rows.len();
    let list: Element<'_, Message> = if rows.is_empty() {
        container(text(format!("No playlists match “{}”.", p.filter.trim())).size(theme::T_SMALL).color(theme::DIM)).padding([theme::S3, theme::S2]).into()
    } else {
        let height = PICKER_ROW * shown.min(PICKER_ROWS) as f32 + if shown > PICKER_ROWS { PICKER_ROW / 2.0 } else { 0.0 };
        // The ticks keep clear of the scrollbar.
        let clear = if shown > PICKER_ROWS { theme::S2 } else { 0.0 };
        scrollable(column(rows).padding(Padding { right: clear, ..Padding::ZERO })).style(theme::scroll).height(height).into()
    };
    let divider = || container(Space::new().height(1)).width(Length::Fill).style(|_| container::Style { background: Some(Background::Color(theme::border())), ..Default::default() });
    let cancel = button(text("Cancel").size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::chip(false)).on_press(m(Save::Close));
    // Done stands out once there is something to apply.
    let done = if p.changed() {
        button(text("Done").size(theme::T_BODY).font(SEMIBOLD).color(theme::on(theme::accent()))).padding([6.0, theme::S4]).style(theme::pill(theme::accent()))
    } else {
        button(text("Done").size(theme::T_BODY).font(SEMIBOLD)).padding([6.0, theme::S4]).style(theme::chip(false))
    }
    .on_press(m(Save::Done));
    let footer = row![Space::new().width(Length::Fill), cancel, done].spacing(theme::S2).align_y(Alignment::Center);
    let card = container(column![head, search, new, divider(), list, divider(), footer].spacing(theme::S2)).padding(theme::S3).width(PICKER_W);
    let card = super::floating("save-in", theme::radius(), card);
    let card = mouse_area(card).interaction(iced::mouse::Interaction::Idle);

    // Beside the button that opened it, above it near the bottom of the window.
    // Placed by its unfiltered height, so it stays put while the search narrows it.
    let all = usize::from(p.can_like()) + app.editable_playlists().count();
    let est_h = 2.0 * theme::S3 + 40.0 + 32.0 + 40.0 + 44.0 + PICKER_ROW * all.clamp(1, PICKER_ROWS) as f32 + if all > PICKER_ROWS { PICKER_ROW / 2.0 } else { 0.0 } + 6.0 * theme::S2;
    let (win_w, win_h) = (app.window_size.width, app.window_size.height);
    // Opening leftwards from a row's button; rightwards from the player bar's, at the left edge.
    let left = p.at.x - PICKER_W + 24.0;
    let x = if left >= 8.0 { left } else { p.at.x - 24.0 };
    let x = x.clamp(8.0, (win_w - PICKER_W - 12.0).max(8.0));
    // Below the pointer if it fits, else above it, else centred on it.
    let (below, above) = (p.at.y + 8.0, p.at.y - est_h - 8.0);
    let y = if below + est_h <= win_h - 12.0 {
        below
    } else if above >= 8.0 {
        above
    } else {
        (p.at.y - est_h / 2.0).clamp(8.0, (win_h - est_h - 12.0).max(8.0))
    };
    let card = crate::ui::grow::grow(card, p.at, app.motion_on());
    let placed = container(card).padding(Padding { left: x, top: y, right: 0.0, bottom: 0.0 });
    let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(m(Save::Close)).on_right_press(m(Save::Close));
    Some(stack![backdrop, placed].into())
}
