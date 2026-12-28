//! The small players: the pop-out one, and the Winamp one with its library of skins.
use super::rows::{action, section, setting, under};
use super::ROW_SIDES;
use crate::app::skins::{inside, Entry, Skn};
use crate::app::{App, Message, Mini};
use crate::ui::theme;
use crate::view::choice::{grid, tile, Tile};
use crate::view::{keyed, mini};
use iced::widget::{column, container, image, row, scrollable, svg, Space};
use iced::{Element, Length, Padding};

/// How tall a skin's picture is, and the narrowest its tile gets.
const PICTURE: f32 = 58.0;
const TILE: f32 = 154.0;
/// With more skins than this they are in a box that scrolls, of which only the
/// rows in view are built: rows this tall, so many to the box.
const MANY: usize = 24;
const TILE_HEIGHT: f32 = PICTURE + 48.0;
const SHOWN: usize = 3;

pub fn players(app: &App, width: f32) -> Element<'_, Message> {
    let small = vec![
        setting(
            "Pop-out player",
            keyed("A small window with the queue and lyrics in a drawer (Ctrl Shift P)."),
            action(if app.widget.id.is_some() { "Close" } else { "Open" }, Message::Widget(crate::app::Wgt::Toggle)),
        ),
        setting("Winamp player", keyed("The classic, always on top (Ctrl M)."), mini::open_button()),
        under("Winamp skins", "Pick one for the Winamp player. You can also drop .wsz files on the window.", skins(app, width - ROW_SIDES)),
    ];
    section("Small players", small)
}

/// The library of skins: the built-in look and each skin, and what can be done with them.
fn skins(app: &App, width: f32) -> Element<'_, Message> {
    let chosen = app.prefs.mini_skin.as_deref();
    let count = app.skins.list.len() + 1;
    let per_row = per_row(width);
    let shelf = if count <= MANY { grid((0..count).map(|i| tile(skin(app, i), PICTURE).into()), per_row, theme::S2) } else { many(app, width, count) };
    let mut buttons = row![action("Add skins…", Message::Mini(Mini::LoadSkin)), action("Open folder", Skn::OpenFolder.into())].spacing(theme::S2);
    if chosen.is_some_and(|path| inside(&app.skins_folder(), path)) {
        buttons = buttons.push(crate::ui::hold::hold("Remove", Message::from(Skn::Remove)).danger(true));
    }
    column![shelf, buttons.align_y(iced::Alignment::Center)].spacing(theme::S3).into()
}

fn per_row(width: f32) -> usize {
    (((width + theme::S2) / (TILE + theme::S2)) as usize).max(1)
}

/// The `i`th tile: the built-in look, then the skins by name.
fn skin(app: &App, i: usize) -> Tile<'_> {
    let chosen = app.prefs.mini_skin.as_deref();
    match i.checked_sub(1).and_then(|i| app.skins.list.get(i)) {
        None => Tile {
            picture: container(svg(crate::ui::icons::logo(app.prefs.logo, 80.0).0).width(40).height(40)).center_x(Length::Fill).into(),
            label: "Built-in",
            on: chosen.is_none(),
            message: Message::Mini(Mini::BuiltIn),
        },
        Some(Entry { path, name, picture }) => Tile {
            picture: match picture {
                Some(handle) => container(image(handle.clone())).center_x(Length::Fill).into(),
                // Still being read.
                None => Space::new().into(),
            },
            label: name,
            on: chosen == Some(path.as_str()),
            message: Message::Mini(Mini::Pick(path.clone())),
        },
    }
}

/// The box for a big library.
fn many(app: &App, width: f32, count: usize) -> Element<'_, Message> {
    // The right side is left to the scrollbar.
    let per_row = per_row(width - theme::S3);
    let (rows, step) = (count.div_ceil(per_row), TILE_HEIGHT + theme::S2);
    let from = ((app.skins.offset / step) as usize).min(rows.saturating_sub(SHOWN));
    let to = (from + SHOWN + 2).min(rows);
    let seen = (from * per_row..(to * per_row).min(count)).map(|i| tile(skin(app, i), PICTURE).height(TILE_HEIGHT).into());
    // Space for the rows above and below, so the scrollbar is as long as all of them.
    let gap = |rows: usize| Space::new().height(rows as f32 * step);
    let all = column![gap(from), grid(seen, per_row, theme::S2), gap(rows - to)];
    let all = container(all).padding(Padding { right: theme::S3, ..Padding::ZERO });
    let list = scrollable(all).on_scroll(|view| Skn::Scrolled(view.absolute_offset().y).into()).style(theme::scroll).height(SHOWN as f32 * step).width(Length::Fill);
    crate::ui::bounce::bounce(list, app.motion_on()).inside().into()
}
