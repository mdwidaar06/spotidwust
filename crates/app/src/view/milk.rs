//! MilkDrop in the full-screen view: its picture over all of it, the bar to go
//! through the presets, and the library the bar opens. And its picture behind
//! the whole app.
use super::{icon, icon_button, SEMIBOLD};
use crate::app::controls::PopoverKind;
use crate::app::milk::{list_height, list_id, Milk, Mlk, EVERY, ROW};
use crate::app::{App, Message};
use crate::gfx::milk::Spot;
use crate::gfx::projector::Screen;
use crate::prefs::Reaction;
use crate::ui::bounce::bounce;
use crate::ui::icons::Icon;
use crate::ui::line::one_line;
use crate::ui::theme;
use iced::widget::{button, column, container, row, scrollable, shader, stack, text, text_input, tooltip, Space};
use iced::{Alignment, Color, Element, Font, Length, Padding};

fn m(message: Mlk) -> Message {
    Message::Milk(message)
}

/// Dark (or light) enough behind the controls to read them on any picture.
fn shaded<'a>(content: impl Into<Element<'a, Message>>, radius: f32) -> Element<'a, Message> {
    container(content).style(theme::rounded(radius, if theme::light() { Color::from_rgba(1.0, 1.0, 1.0, 0.72) } else { Color::from_rgba(0.0, 0.0, 0.0, 0.55) })).into()
}

/// The picture, in that spot of the window.
fn screen(app: &App, spot: Spot) -> Option<Screen<Message>> {
    // As the other visualisers take the music: calm with motion off, whatever is chosen.
    let swing = match if app.motion_on() { app.prefs.viz_reaction } else { Reaction::Calm } {
        Reaction::Calm => 0.6,
        Reaction::Normal => 1.0,
        Reaction::Lively => 1.4,
    };
    let page = spot == Spot::Page;
    Some(Screen {
        projector: app.panel.milk.as_ref()?.projector.clone(),
        swing,
        // Another device's music can't be heard here. Out of sight it rests.
        playing: app.player.playing && app.music_heard() && app.visible,
        colours: app.prefs.milk.colours.then_some(|seen| m(Mlk::Seen(seen))),
        change: app.milk_every().map(|seconds| (seconds, m(Mlk::Next))),
        longest: app.milk_longest(!page),
        each: if page { app.milk_each().unwrap_or_default() } else { app.milk_behind_each() },
        radius: if page { theme::radius() } else { 0.0 },
        // Behind the app never so much that its text would be hard to read.
        strength: if page { 1.0 } else { app.prefs.milk.strength * 0.7 },
        spot,
    })
}

/// The picture behind the app, if it's wanted there.
pub fn behind(app: &App, spot: Spot) -> Option<Element<'_, Message>> {
    let screen = screen(app, spot).filter(|_| app.milk_behind())?;
    Some(shader(screen).width(Length::Fill).height(Length::Fill).into())
}

/// The picture, with the `tabs` where the other pages of the view have them.
pub fn page<'a>(app: &'a App, tabs: Element<'a, Message>, place: Padding, close: Element<'a, Message>) -> Element<'a, Message> {
    let Some(screen) = screen(app, Spot::Page) else { return Space::new().into() };
    let tabs = shaded(tabs, theme::segment_well(&iced::Theme::Dark).border.radius.top_left);
    let picture = shader(screen).width(Length::Fill).height(Length::Fill);
    let bar = container(bar(app)).center_x(Length::Fill).align_bottom(Length::Fill).padding(theme::S4);
    let close = container(shaded(close, 16.0)).padding(theme::S3);
    stack![picture, container(tabs).padding(place), bar, close].width(Length::Fill).height(Length::Fill).into()
}

fn bar(app: &App) -> Element<'_, Message> {
    let Some(milk) = &app.panel.milk else { return Space::new().into() };
    let prefs = &app.prefs.milk;
    let name = container(one_line(milk.library.name(milk.now)).size(theme::T_BODY)).center_x(230);
    let (every, tip) = match prefs.every {
        0 => (None, "Stays on this preset".to_string()),
        seconds => (Some(text(format!("{seconds} s")).size(theme::T_SMALL)), format!("Changes every {seconds} seconds")),
    };
    let color = if every.is_some() { theme::text() } else { theme::dim() };
    let next = EVERY.iter().position(|every| *every == prefs.every).map_or(0, |i| (i + 1) % EVERY.len());
    let timer = button(row![icon(Icon::Timer, theme::ICON_PLAYER, color)].push(every).spacing(theme::S1).height(Length::Fill).align_y(Alignment::Center)).height(32).padding([0.0, theme::S2]).style(theme::bare).on_press(m(Mlk::Every(EVERY[next])));
    let timer = super::tip_at(super::bead("milk-every", 16.0, false, timer), tip, tooltip::Position::Top);
    let shuffle = icon_button(Icon::Shuffle, if prefs.shuffle { "In a random order" } else { "In the order of the list" }, m(Mlk::Shuffle(!prefs.shuffle)), prefs.shuffle);
    let list = super::controls::bar_button(app, PopoverKind::Presets, Icon::ListMusic, "milk-list", "Presets".to_string(), false);
    let bar = row![icon_button(Icon::ChevronLeft, "Previous preset", m(Mlk::Go(-1)), false), name, icon_button(Icon::ChevronRight, "Next preset", m(Mlk::Go(1)), false), heart(milk, milk.now), timer, shuffle, list];
    shaded(container(bar.spacing(2).align_y(Alignment::Center)).padding(theme::S1), theme::radius_bar().min(20.0))
}

/// Makes a preset a favourite, and shows whether it is one.
fn heart<'a>(milk: &Milk, preset: usize) -> Element<'a, Message> {
    let on = milk.hearts.binary_search(&preset).is_ok();
    let look = if on { super::icon_filled(Icon::Heart, theme::ICON_ROW, theme::accent()) } else { icon(Icon::Heart, theme::ICON_ROW, theme::dim()) };
    let press = button(container(look).center(Length::Fill)).width(32).height(32).padding(0).style(theme::row_button(false)).on_press(m(Mlk::Favourite(preset)));
    super::tip_for(press, if on { "No longer a favourite" } else { "Add to favourites" })
}

/// The library: its shelves on the left, and what is on the chosen one.
pub fn card(app: &App) -> Element<'_, Message> {
    let Some(milk) = &app.panel.milk else { return Space::new().into() };
    let count = match milk.list.len() {
        1 => "1 preset".to_string(),
        n if n > 999 => format!("{},{:03} presets", n / 1000, n % 1000),
        n => format!("{n} presets"),
    };
    let head = row![text("Presets").size(theme::T_LABEL).font(SEMIBOLD).width(Length::Fill), text(count).size(theme::T_SMALL).color(theme::dim())].align_y(Alignment::Center);
    let find = text_input("Find a preset or who made it", &milk.find).on_input(|words| m(Mlk::Find(words))).padding([6.0, theme::S3]).size(theme::T_BODY).style(theme::input);

    // Thousands: only the rows on screen are built.
    let height = list_height(app.window_size);
    let from = ((milk.offset / ROW) as usize).min(milk.list.len());
    let to = (from + (height / ROW) as usize + 2).min(milk.list.len());
    let gap = |rows: usize| Space::new().height(rows as f32 * ROW);
    let mut list = column![gap(from)];
    for preset in &milk.list[from..to] {
        list = list.push(entry(milk, *preset));
    }
    let list = scrollable(list.push(gap(milk.list.len() - to))).id(list_id()).on_scroll(|view| m(Mlk::Scrolled(view.absolute_offset().y))).style(theme::scroll).auto_scroll(true).height(Length::Fill);
    let nothing = milk.list.is_empty().then(|| {
        let words = if milk.find.trim().is_empty() { "No favourites yet. The heart beside a preset adds it here." } else { "Nothing found here. Look under All, or try other words." };
        container(text(words).size(theme::T_BODY).color(theme::dim())).padding(theme::S3)
    });
    let list = stack![bounce(list, app.motion_on())].push(nothing).width(Length::Fill).height(height);

    let chosen = &app.prefs.milk.shelf;
    let shelves = milk.library.shelves().into_iter().map(|shelf| {
        let on = shelf == *chosen;
        let name = text(shelf.label().to_string()).size(theme::T_BODY).font(if on { SEMIBOLD } else { Font::DEFAULT }).color(if on { theme::accent() } else { theme::text() });
        button(name).width(Length::Fill).padding([5.0, theme::S2]).style(theme::row_button(on)).on_press(m(Mlk::Shelf(shelf))).into()
    });
    let shelves = scrollable(column(shelves).spacing(1).padding(Padding { right: theme::S2, ..Padding::ZERO })).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4))).style(theme::scroll).auto_scroll(true);
    let shelves = bounce(shelves, app.motion_on());

    let add = row![icon(Icon::Plus, theme::ICON_ROW, theme::dim()), column![text("Add your own…").size(theme::T_BODY), text("Put .milk files in the folder that opens").size(theme::T_SMALL).color(theme::dim())].spacing(1)];
    column![
        container(head).padding([theme::S1, theme::S2]),
        find,
        row![container(shelves).width(122).height(height), list].spacing(theme::S2),
        super::controls::divider(),
        button(add.spacing(theme::S3).align_y(Alignment::Center)).width(Length::Fill).padding(theme::S2).style(theme::row_button(false)).on_press(m(Mlk::Folder)),
    ]
    .spacing(theme::S1)
    .into()
}

fn entry(milk: &Milk, preset: usize) -> Element<'_, Message> {
    let on = preset == milk.now;
    let (font, color) = if on { (SEMIBOLD, theme::accent()) } else { (Font::DEFAULT, theme::text()) };
    let (title, by) = milk.library.title(preset);
    let about = by.into_iter().chain(milk.library.folder(preset).split(['/', '\\'])).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
    let name = column![one_line(title).size(theme::T_BODY).font(font).color(color), one_line(about).size(theme::T_SMALL).color(theme::dim())].spacing(1).width(Length::Fill).clip(true);
    let note = milk.library.simplified(preset).then(|| super::tip_for(text("simplified").size(theme::T_CAPTION).color(theme::faint()), "Looks simpler here than in MilkDrop"));
    let line = row![name].push(note).push(heart(milk, preset)).spacing(theme::S2).height(Length::Fill).align_y(Alignment::Center);
    // The right side is wider, for the scrollbar.
    let padding = Padding { left: theme::S2, right: theme::S3, ..Padding::ZERO };
    button(line).width(Length::Fill).height(ROW).padding(padding).style(theme::row_button(on)).on_press(m(Mlk::Pick(preset))).into()
}
