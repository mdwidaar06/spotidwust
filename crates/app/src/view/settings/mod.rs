//! Settings: one long page to scroll through, a list of its parts down the
//! side, and a field to find a setting by name. Themes come first, one click each; the single styles
//! behind them show what they look like, and the finer settings are folded
//! away until asked for. One file per tab; `rows` has what they are made of.
mod colours;
mod find;
mod general;
mod look;
mod lyrics;
mod player;
mod rows;
mod visualisers;
mod fonts;

pub(super) use rows::{action, section, setting, slider_to, switch, under};

use super::{icon, BOLD, SEMIBOLD};
use crate::app::settings::{part_id, Set, Tab};
use crate::app::{App, Message, Page};
use crate::ui::theme;
use iced::widget::{button, column, container, responsive, row, scrollable, space, text, text_input};
use iced::{Alignment, Element, Length, Padding};
use std::sync::LazyLock;

const PAGE: Padding = Padding { top: 20.0, right: 24.0, bottom: 16.0, left: 24.0 };
/// The widest the page's column gets.
const COLUMN: f32 = 760.0;
/// The inner width of a row with tiles, from the column's.
const ROW_SIDES: f32 = (theme::S1 + theme::S3) * 2.0;

/// The list of tabs: its width with names, and as icons alone.
const NAV: f32 = 168.0;
const NAV_ICONS: f32 = 40.0;
/// Narrower than this, the tabs are icons alone.
const NAV_NAMES_FROM: f32 = 760.0;

pub fn settings(app: &App) -> Element<'_, Message> {
    responsive(move |size| {
        let names = size.width >= NAV_NAMES_FROM;
        let nav = if names { NAV } else { NAV_ICONS };
        page(app, (size.width - PAGE.left - PAGE.right - nav - theme::S4).min(COLUMN), names)
    })
    .into()
}

thread_local! {
    /// Whether the page is too narrow for a control beside its name.
    static STACKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Narrower than this, a setting's control goes under its name.
const STACK_UNDER: f32 = 520.0;

/// What is in one part of the page.
fn part(app: &App, tab: Tab, width: f32) -> iced::widget::Column<'_, Message> {
    match tab {
        Tab::Look => look::tab(app, width),
        Tab::Colours => colours::tab(app, width),
        Tab::Text => fonts::tab(app),
        Tab::Player => player::tab(app, width),
        Tab::Visualisers => visualisers::tab(app, width),
        Tab::Lyrics => lyrics::tab(app, width),
        Tab::Sound => column![section("Playback engine", super::engine::rows(app)), section("Sound output", vec![super::controls::output_row(app)])].push(super::engine::soloist(app).map(|rows| section("Spotify Soloist", rows))).push(section("Equalizer", super::eq::rows(app))),
        Tab::App => general::tab(app, width),
    }
}

fn page(app: &App, width: f32, names: bool) -> Element<'_, Message> {
    STACKED.with(|s| s.set(width < STACK_UNDER));
    let tab = app.settings.tab;
    let finding = !app.settings.find.trim().is_empty();
    // One long page, a part for each name in the list.
    let body = if finding {
        find::results(&app.settings.find)
    } else {
        column(Tab::ALL.map(|t| {
            let name = row![icon(t.icon(), theme::ICON_ROW, theme::dim()), text(t.label()).size(theme::T_HEADING).font(BOLD)].spacing(theme::S2 + 2.0).align_y(Alignment::Center);
            let part = column![container(name).padding([0.0, theme::S1]), part(app, t, width).spacing(theme::S5)].spacing(theme::S4);
            container(part).id(part_id(t)).padding(Padding { bottom: theme::S5, ..Padding::ZERO }).into()
        }))
    };
    let field = text_input("Find a setting", &app.settings.find)
        .on_input(|s| Set::Find(s).into())
        .padding([7.0, theme::S3])
        .size(theme::T_BODY)
        .width(if names { Length::Fixed(220.0) } else { Length::Fill })
        .style(theme::input);
    let name = text("Settings").size(theme::T_TITLE).font(BOLD);
    let head: Element<'_, Message> = if names { row![name, space::horizontal(), field].align_y(Alignment::Center).into() } else { column![name, field].spacing(theme::S3).into() };
    let head = container(head).padding(Padding { bottom: theme::S4, ..PAGE }).max_width(COLUMN + NAV + theme::S4 + PAGE.left + PAGE.right);

    let tabs = Tab::ALL.into_iter().map(|t| {
        let on = t == tab && !finding;
        let mark = icon(t.icon(), theme::ICON_ROW, if on { theme::text() } else { theme::dim() });
        if names {
            let label = text(t.label()).size(theme::T_LABEL).font(if on { SEMIBOLD } else { iced::Font::DEFAULT }).color(if on { theme::text() } else { theme::dim() });
            button(row![mark, label].spacing(theme::S3).align_y(Alignment::Center).height(Length::Fill)).width(Length::Fill).height(36).padding([0.0, theme::S3]).style(theme::row_button(on)).on_press(Set::Tab(t).into()).into()
        } else {
            super::tip_for(button(container(mark).center(Length::Fill)).width(NAV_ICONS).height(36).padding(0).style(theme::row_button(on)).on_press(Set::Tab(t).into()), t.label())
        }
    });
    let nav = container(column(tabs).spacing(2).width(if names { NAV } else { NAV_ICONS })).padding(Padding { left: PAGE.left, top: theme::S1, ..Padding::ZERO });

    let body = container(body.spacing(theme::S5).max_width(COLUMN)).padding(Padding { top: theme::S1, left: theme::S4, bottom: PAGE.bottom + super::foot(), ..PAGE });
    let list = scrollable(body).id(Page::Settings.scroll_id()).on_scroll(|v| Message::Scrolled(Page::Settings, v)).width(Length::Fill).height(Length::Fill).style(theme::scroll).auto_scroll(true);
    column![head, row![nav, crate::ui::bounce::bounce(list, app.motion_on())]].into()
}

/// The loudness of some song, for the seek bars in the tiles.
static WAVE: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..240)
        .map(|i| {
            let x = i as f32 / 240.0;
            // Verses and choruses, with a beat in them.
            let part = 0.45 + 0.4 * (x * 14.0).sin().max(-0.4);
            let beat = 0.62 + 0.38 * (i as f32 * 1.9 + (i as f32 * 0.37).sin() * 2.0).sin().abs();
            (part * beat * (x * 18.0).min(1.0) * ((1.0 - x) * 12.0).min(1.0)).clamp(0.05, 1.0)
        })
        .collect()
});
