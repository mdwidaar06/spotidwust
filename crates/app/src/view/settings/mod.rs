//! Settings: a page for each tab, the list of them down the side, and a field
//! to find a setting by name. In a tab what most people look for comes first,
//! and the finer settings are folded away until asked for. One file per tab; `rows` has what they are made of.
mod colours;
mod find;
mod general;
mod look;
mod lyrics;
mod player;
mod rows;
mod small;
mod visualisers;
mod fonts;

pub(super) use rows::{action, section, setting, slider_to, switch, under};

use super::{icon, BOLD, SEMIBOLD};
use crate::app::settings::{Set, Tab};
use crate::app::{App, Message, Page};
use crate::ui::icons::Icon;
use crate::ui::theme;
use iced::widget::{button, column, container, responsive, row, scrollable, space, text, text_input};
use iced::{Alignment, Element, Length, Padding};
use std::sync::LazyLock;

const PAGE: Padding = Padding { top: 20.0, right: 24.0, bottom: 16.0, left: 24.0 };
/// The widest the page's column gets.
const COLUMN: f32 = 760.0;
/// The inner width of a row with tiles, from the column's.
const ROW_SIDES: f32 = (theme::S1 + theme::S3) * 2.0;

/// The width of the list of tabs.
const NAV: f32 = 168.0;
/// Narrower than this, the tabs are above the page instead of beside it.
const NAV_FROM: f32 = 760.0;

pub fn settings(app: &App) -> Element<'_, Message> {
    responsive(move |size| {
        let beside = size.width >= NAV_FROM;
        let nav = if beside { NAV + theme::S4 } else { 0.0 };
        page(app, (size.width - PAGE.left - PAGE.right - nav).min(COLUMN), beside)
    })
    .into()
}

thread_local! {
    /// Whether the page is too narrow for a control beside its name.
    static STACKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Narrower than this, a setting's control goes under its name.
const STACK_UNDER: f32 = 520.0;

/// What is in a tab.
fn part(app: &App, tab: Tab, width: f32) -> iced::widget::Column<'_, Message> {
    match tab {
        Tab::Look => look::tab(app, width),
        Tab::Colours => colours::tab(app, width),
        Tab::Text => fonts::tab(app),
        Tab::Player => player::tab(app, width),
        Tab::Visualisers => visualisers::tab(app, width),
        Tab::Lyrics => lyrics::tab(app, width),
        Tab::Sound => column![section("Sound output", vec![super::controls::output_row(app)]), section("Playback engine", super::engine::rows(app))].push(super::engine::soloist(app).map(|rows| section("Spotify Soloist", rows))).push(section("Equalizer", super::eq::rows(app))),
        Tab::App => general::tab(app),
    }
}

fn page(app: &App, width: f32, beside: bool) -> Element<'_, Message> {
    STACKED.with(|s| s.set(width < STACK_UNDER));
    let tab = app.settings.tab;
    let finding = !app.settings.find.trim().is_empty();
    let body = if finding {
        find::results(&app.settings.find)
    } else {
        let name = column![text(tab.label()).size(theme::T_HEADING).font(BOLD), text(tab.about()).size(theme::T_SMALL).color(theme::dim())].spacing(2);
        column![container(name).padding([0.0, theme::S1]), part(app, tab, width).spacing(theme::S5)].push(tab.next().map(next))
    };
    let field = text_input("Find a setting", &app.settings.find)
        .on_input(|s| Set::Find(s).into())
        .padding([7.0, theme::S3])
        .size(theme::T_BODY)
        .width(if beside { 220.0 } else { 180.0 })
        .style(theme::input);
    let name = text("Settings").size(theme::T_TITLE).font(BOLD);
    let head = row![name, space::horizontal(), field].align_y(Alignment::Center);
    let head = container(head).padding(Padding { bottom: theme::S4, ..PAGE }).max_width(COLUMN + NAV + theme::S4 + PAGE.left + PAGE.right);

    let tab = |t: Tab| {
        let on = t == tab && !finding;
        let color = if on { theme::text() } else { theme::dim() };
        let label = text(t.label()).size(if beside { theme::T_LABEL } else { theme::T_BODY }).font(if on { SEMIBOLD } else { iced::Font::DEFAULT }).color(color);
        // Above the page there's room for the names alone.
        let line = row![].push(beside.then(|| icon(t.icon(), theme::ICON_ROW, color))).push(label).spacing(theme::S3).align_y(Alignment::Center).height(Length::Fill);
        button(line).height(if beside { 36.0 } else { 32.0 }).padding([0.0, if beside { theme::S3 } else { theme::S2 + 2.0 }]).style(theme::row_button(on)).on_press(Set::Tab(t).into())
    };
    let nav: Element<'_, Message> = if beside {
        // A gap between the kinds of tabs.
        let tabs = Tab::ALL.into_iter().flat_map(|t| [t.begins().then(|| space::vertical().height(theme::S3).into()), Some(tab(t).width(Length::Fill).into())]);
        container(column(tabs.flatten()).spacing(2).width(NAV)).padding(Padding { left: PAGE.left, top: theme::S1, ..Padding::ZERO }).into()
    } else {
        container(row(Tab::ALL.map(|t| tab(t).into())).spacing(2).wrap()).padding(Padding { left: PAGE.left - theme::S2, right: PAGE.right, bottom: theme::S3, top: 0.0 }).into()
    };

    let body = container(body.spacing(theme::S5).max_width(COLUMN)).padding(Padding { top: theme::S1, left: if beside { theme::S4 } else { PAGE.left }, bottom: PAGE.bottom + super::foot(), ..PAGE });
    let list = scrollable(body).id(Page::Settings.scroll_id()).on_scroll(|v| Message::Scrolled(Page::Settings, v)).width(Length::Fill).height(Length::Fill).style(theme::scroll).auto_scroll(true);
    let list = crate::ui::bounce::bounce(list, app.motion_on());
    if beside { column![head, row![nav, list]].into() } else { column![head, nav, list].into() }
}

/// At the end of a tab: on to the next.
fn next<'a>(tab: Tab) -> Element<'a, Message> {
    let line = row![text(tab.label()).size(theme::T_LABEL).font(SEMIBOLD), icon(Icon::ChevronRight, 14.0, theme::dim())].spacing(theme::S2).align_y(Alignment::Center);
    let on = button(row![text("Next").size(theme::T_SMALL).color(theme::dim()), line].spacing(theme::S2).align_y(Alignment::Center)).padding([theme::S2, theme::S3]).style(theme::ghost).on_press(Set::Tab(tab).into());
    container(on).align_right(Length::Fill).into()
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
