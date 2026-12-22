//! MilkDrop in the full-screen view: its picture over all of it, the bar to go
//! through the presets, and the list the bar opens.
use super::{icon, icon_button, SEMIBOLD};
use crate::app::controls::PopoverKind;
use crate::app::milk::{list_height, list_id, Entry, Mlk, EVERY, ROW};
use crate::app::{App, Message};
use crate::gfx::projector::Screen;
use crate::prefs::Reaction;
use crate::ui::bounce::bounce;
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::{button, column, container, row, scrollable, shader, stack, text, tooltip, Space};
use iced::{Alignment, Color, Element, Font, Length, Padding};

fn m(message: Mlk) -> Message {
    Message::Milk(message)
}

/// Dark enough behind the controls to read them on any picture, even a white one.
fn shaded<'a>(content: impl Into<Element<'a, Message>>, radius: f32) -> Element<'a, Message> {
    container(content).style(theme::rounded(radius, Color::from_rgba(0.0, 0.0, 0.0, 0.55))).into()
}

/// The picture, with the `tabs` where the other pages of the view have them.
pub fn page<'a>(app: &'a App, tabs: Element<'a, Message>, place: Padding, close: Element<'a, Message>) -> Element<'a, Message> {
    let Some(milk) = &app.panel.milk else { return Space::new().into() };
    let tabs = shaded(tabs, theme::segment_well(&iced::Theme::Dark).border.radius.top_left);
    // As the other visualisers take the music: calm with motion off, whatever is chosen.
    let swing = match if app.motion_on() { app.prefs.viz_reaction } else { Reaction::Calm } {
        Reaction::Calm => 0.6,
        Reaction::Normal => 1.0,
        Reaction::Lively => 1.4,
    };
    let picture = Screen {
        projector: milk.projector.clone(),
        swing,
        // Another device's music can't be heard here.
        playing: app.player.playing && app.ctl.devices.remote.is_none(),
        change: app.milk_every().map(|seconds| (seconds, m(Mlk::Next))),
        longest: app.milk_longest(),
        radius: theme::radius(),
    };
    let picture = shader(picture).width(Length::Fill).height(Length::Fill);
    let bar = container(bar(app)).center_x(Length::Fill).align_bottom(Length::Fill).padding(theme::S4);
    let close = container(shaded(close, 16.0)).padding(theme::S3);
    stack![picture, container(tabs).padding(place), bar, close].width(Length::Fill).height(Length::Fill).into()
}

fn bar(app: &App) -> Element<'_, Message> {
    let Some(milk) = &app.panel.milk else { return Space::new().into() };
    let prefs = &app.prefs.milk;
    let name = container(one_line(milk.list[milk.current()].name()).size(theme::T_BODY)).center_x(230);
    let (every, tip) = match prefs.every {
        0 => (None, "Stays on this preset".to_string()),
        seconds => (Some(text(format!("{seconds} s")).size(theme::T_SMALL)), format!("Changes every {seconds} seconds")),
    };
    let color = if every.is_some() { theme::TEXT } else { theme::DIM };
    let next = EVERY.iter().position(|every| *every == prefs.every).map_or(0, |i| (i + 1) % EVERY.len());
    let timer = button(row![icon(Icon::Timer, theme::ICON_PLAYER, color)].push(every).spacing(theme::S1).height(Length::Fill).align_y(Alignment::Center)).height(32).padding([0.0, theme::S2]).style(theme::bare).on_press(m(Mlk::Every(EVERY[next])));
    let timer = super::tip_at(super::bead("milk-every", 16.0, false, timer), tip, tooltip::Position::Top);
    let shuffle = icon_button(Icon::Shuffle, if prefs.shuffle { "In a random order" } else { "In the order of the list" }, m(Mlk::Shuffle(!prefs.shuffle)), prefs.shuffle);
    let list = super::controls::bar_button(app, PopoverKind::Presets, Icon::ListMusic, "milk-list", "Presets".to_string(), false);
    let bar = row![icon_button(Icon::ChevronLeft, "Previous preset", m(Mlk::Go(-1)), false), name, icon_button(Icon::ChevronRight, "Next preset", m(Mlk::Go(1)), false), timer, shuffle, list];
    shaded(container(bar.spacing(2).align_y(Alignment::Center)).padding(theme::S1), theme::radius_bar().min(20.0))
}

/// The presets, ours first, and the way to more of them.
pub fn card(app: &App) -> Element<'_, Message> {
    let Some(milk) = &app.panel.milk else { return Space::new().into() };
    // A folder can hold thousands: only the rows on screen are built.
    let height = list_height(app.window_size);
    let from = ((milk.offset / ROW) as usize).min(milk.list.len());
    let to = (from + (height / ROW) as usize + 2).min(milk.list.len());
    let gap = |rows: usize| Space::new().height(rows as f32 * ROW);
    let mut list = column![gap(from)];
    for (i, entry) in milk.list.iter().enumerate().take(to).skip(from) {
        list = list.push(preset(entry, i == milk.current(), m(Mlk::Pick(i))));
    }
    let list = scrollable(list.push(gap(milk.list.len() - to))).id(list_id()).on_scroll(|view| m(Mlk::Scrolled(view.absolute_offset().y))).style(theme::scroll);
    let add = row![icon(Icon::Plus, theme::ICON_ROW, theme::DIM), column![text("Add your own…").size(theme::T_BODY), text("Put .milk files in the folder that opens").size(theme::T_SMALL).color(theme::DIM)].spacing(1)];
    column![
        container(text("Presets").size(theme::T_LABEL).font(SEMIBOLD)).padding([theme::S1, theme::S2]),
        container(bounce(list, app.motion_on())).max_height(height),
        super::controls::divider(),
        button(add.spacing(theme::S3).align_y(Alignment::Center)).width(Length::Fill).padding(theme::S2).style(theme::row_button(false)).on_press(m(Mlk::Folder)),
    ]
    .spacing(theme::S1)
    .into()
}

fn preset<'a>(entry: &Entry, on: bool, pick: Message) -> Element<'a, Message> {
    let (font, color) = if on { (SEMIBOLD, theme::accent()) } else { (Font::DEFAULT, theme::TEXT) };
    let name = one_line(entry.name()).size(theme::T_BODY).font(font).color(color).width(Length::Fill);
    let note = entry.simplified.then(|| super::tip_for(text("simplified").size(theme::T_CAPTION).color(theme::FAINT), "Looks simpler here than in MilkDrop"));
    let line = row![name].push(note).push(on.then(|| icon(Icon::Check, 14.0, theme::accent()))).spacing(theme::S2).height(Length::Fill).align_y(Alignment::Center);
    // The right side is wider, for the scrollbar.
    let padding = Padding { left: theme::S2, right: theme::S4, ..Padding::ZERO };
    button(line).width(Length::Fill).height(ROW).padding(padding).style(theme::row_button(false)).on_press(pick).into()
}
